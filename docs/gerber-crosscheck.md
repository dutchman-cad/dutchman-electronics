# Gerber crosscheck

We measured all 20 original CC0 fixtures with KiCad 10.0.8 as an
executable only, comparing fresh fabrication exports with an independent STEP
export and with our KiCad-reader package. We use no KiCad source code.
The release module SHA-256 is `21500309e2c45f61ebbb935463722b86e85ca7a0dea33f5e2051c27d6363ba54`.

We require boundary Hausdorff ≤ 0.01 mm and absolute net union-area difference
≤ 0.5% for PASS. Coordinates remain in the shared export frame, in millimeters.
Both reads request all copper and laminate, retaining each format's coating policy.
A dash means unavailable, not zero. Height and volume differences remain in the
details but do not determine these planar verdicts. These are measurements of
exported geometry.

| Comparison | Original measurement | Current measurement |
|---|---|---|
| STEP layers, excluding substrate caps | 42 PASS / 40 FAIL | 52 PASS / 30 FAIL |
| STEP substrate caps | Unavailable: non-solid reference body | 32 PASS / 8 FAIL |
| KiCad package layers | 70 PASS / 66 FAIL | 88 PASS / 46 FAIL |

We now measure 40 substrate caps. We also match the two inner copper names,
removing the two extra unmatched-name entries from the package comparison.
The current STEP total is **84 PASS / 38 FAIL**.

## Causes and corrections

### Drills and copper

We read `TF.FileFunction,MixedPlating` and take plating from each tool's
`TA.AperFunction`: both component and via drills, including plated and unplated
G85 slots. A tool without plating in a mixed file leaves its holes out with a
note. The regression snippets are original hand-written CC0 text.
We represent through drills as hole-only pads and keep partial-depth spans.

We cut copper and laminate at physical drills. We take mask openings and
legend ink from their own images, without inventing mask openings or trimming
plotted ink again. This fixes the dropped mixed drill files and the missing
bottom silkscreen layers. We retain a 0.0005 mm drawing chord tolerance and
0.0001 mm simplification tolerance for fabrication artwork. The coarser default
was responsible for the remaining castellated area error and rounded-boundary
mask errors.

We still measure copper differences at plated bores. The drill files give
nominal tool diameters; KiCad's copper export exposes the plated bore, while
our fabrication copper sheet is cut at the nominal drill and its lining is a
separate plating model. For example, a 0.8 mm component drill has a roughly
0.7490 mm bore in the reference copper, giving about 0.0255 mm radial boundary
difference. Via copper uses another observed bore convention (0.374508 mm for
a nominal 0.4 mm drill). The Gerber set does not specify plating thickness;
we retain the existing note about the assumed 0.025 mm lining. We do not change
nominal drill sizes to force these projections to match.

### Inner copper

We name inner copper from X2 stack position: `Copper,L2,Inr` becomes `In1.Cu`,
not the export filename. Both inner overlays now pair with the KiCad package.
Their remaining geometric failures are at plated bores, not unmatched names.

### Mask and castellations

We found complementary mask-coat edges differing by about 0.00003 mm around
(130, -150). The resulting narrow partition seams created distant interior
boundaries and a roughly 14.5 mm Hausdorff error despite negligible missing
area. We apply closing with a 0.0001 mm radius when combining multiple mask coats for
comparison, retain their raw union area in the JSON, and report the
normalization. A regression keeps a real 0.2 mm hole open. This changes the
comparison, not the reader's mask image. Together with faithful mask openings
and finer curve drawing, `k10-all-features` mask top now **PASS**:
0.000042% area difference and 0.005114 mm Hausdorff.

We clip both packages' copper and finish to the same board outline, retaining
raw areas, as the STEP comparison already does. The original castellated
207.0801% package error included copper outside the board. With clipping and
fine curve drawing, copper top now **PASS**:
0.017686% and 0.000497 mm. We keep drill notches
in the exterior outline; interior holes are not the clipping domain.

### Silkscreen: actual export differences

We confirmed that the original 77%, 45%, and 44% losses mainly came from
applying the default mask-clipping policy to already plotted Gerber ink.
We preserve that ink now. The following remaining differences include ink the
Gerber really draws across drills, which the STEP export cuts away, and small
glyph/line-join differences. We leave the reader's source artwork intact.

| Board | Side | KiCad package mm² | Gerber package mm² | Gerber extra mm² | Reference missing mm² |
|---|---|---:|---:|---:|---:|
| k10-zone-thermal | top | 0.636737 | 0.674165 | 0.054108 | 0.016680 |
| k10-pad-shapes-turned | top | 1.870612 | 1.887393 | 0.060451 | 0.043670 |
| k10-oval-drills | top | 0.686940 | 0.901559 | 0.230243 | 0.015625 |
| k10-mask-shapes | bottom | 0.893502 | 0.901577 | 0.026081 | 0.018007 |
| k10-pad-shapes-turned | bottom | 1.917856 | 1.932376 | 0.061244 | 0.046723 |

We checked the raw positive legend primitives against the difference witnesses:

- `k10-zone-thermal`: the Gerber ink boundary at (115.095851, -114.747430)
  lies inside the 0.4 mm-radius drill at (115, -115); its distance from STEP ink
  is 0.127806 mm. The point is within 0.000001 mm of the raw plotted stroke edge.
- `k10-oval-drills`: the raw ink boundary at (125.585862, -110.205941) lies
  inside the plated G85 slot from (125.48, -110.3) to (126.52, -109.7), width
  0.8 mm. The largest extra ink piece is 0.211097 mm²; the STEP cuts it away.
- The two formerly missing bottom layers now have positive ink area. Their
  remaining boundary differences are approximately 0.0138 mm and 0.0261 mm,
  rather than missing-layer failures.
- `k10-text-box`: the reference witness (150.314911, -143.844670) is
  1.609944 mm from the nearest raw Gerber stroke/region edge. The package
  witness (150.314911, -142.234726) is on that raw edge. This is an exported
  text-layout difference, not a missing draw command or a frame translation.
- The smaller silk and copper-text failures on `k10-silkscreen`,
  `k10-copper-shapes`, `k10-pad-shapes`, and `k10-text-vars` remain at plotted
  glyph edges and joins, roughly 0.014–0.034 mm. We preserve the Gerber strokes
  rather than substituting the KiCad reader's fitted text outlines.

### Substrate and laminate

We filter non-solid coating sheets before selecting the reference substrate.
We retain strict non-solid rejection for other body comparisons. The regression
writes a real STEP assembly with a solid and a planar coating, checks strict
rejection, then selects the solid with coating filtering enabled.

We now obtain substrate measurements on every board. The remaining cap failures
are real differences in the reference export: isolated vias are not drilled
into its substrate. For `k10-one-zone`, the reference cap has zero openings and
area 1500.000000 mm², while our cap has the 0.4 mm drill at (125, -115) and
area 1499.874727 mm². We keep the drill and report the 15 mm boundary distance.
We do not fill holes to make the reference pass.

We also located the remaining `k10-all-features` laminate mismatch. At through
vias (105, -150), (110, -150), (130, -128), and (130, -145), the KiCad package's
laminate sheet contains material under tenting, while the Gerber laminate has
the physical drills. The blind drills at (120, -150) and (130, -150) cut only
the top laminate; the buried drill at (125, -150) cuts neither outer face.
This explains the large boundary distance with small net area difference.
The mask remains covered wherever its own image is tented.

## Drawing budget

We counted the original `bezier-step` silk export's 6,993 straight draws in
Rust, using the original writer's stadium point-charge calculation. They
request **253,291 points** against a **200,000-point** budget, reproducing
**1,475 omitted areas** and 29 unused budget points exactly. The repeated round
ends spend points without adding visible geometry.

We union dense dark artwork before handing areas to the writer. We cap this
preprocessing at an estimated two million tessellation points; larger work
retains exact areas for the writer's existing budget and loss notes. We do not
raise the 200,000-point drawing budget. Regressions check redundant overlapping
strokes and the bounded fallback.

We emit **4,199 silk points** and **4,199 copper points** for `bezier-step` in this run, with no drawing-budget loss note. Both measured silk and copper comparisons pass. Emitted points are measured after final simplification; they are not the original stadium charges.

## Reproduce

We use a release `dutchman-electronics` binary and the dependencies in
[the comparison guide](../tools/layer-compare/README.md):

```sh
python3 tools/layer-compare/gerber_crosscheck.py path/to/release/dutchman-electronics --output .lane/gerber-crosscheck-new
```

We require a fresh output directory and KiCad 10.0.8. We retain export commands,
Gerbers, STEP, both packages, reader notes, signed difference polygons, and
numerical witnesses. `--reuse-exports PREVIOUS_OUTPUT` can rebuild both packages
against recorded successful exports without rerunning the exporter; the recorded
version must still be 10.0.8. The measurement below uses fresh exports.

## Measured layers

### Gerber against KiCad STEP

84 PASS / 38 FAIL.

| Board | Layer | Reference mm² | Gerber mm² | Area diff % | Hausdorff mm | Result | Details |
|---|---|---:|---:|---:|---:|---|---|
| bezier-step | copper top | 30.910057 | 30.986726 | 0.248037 | 0.006893 | PASS |  |
| bezier-step | mask bottom | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| bezier-step | mask top | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 12000.000000000 mm2) |
| bezier-step | silkscreen top | 30.910057 | 30.986726 | 0.248037 | 0.006893 | PASS | z range differs |
| bezier-step | board bottom | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-step | board top | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-all-features | copper bottom | 13.095002 | 12.863640 | 1.766800 | 0.025498 | FAIL | outline differs (area 1.767 %; Hausdorff 0.025497559665920166 mm); thickness/volume differs (ref 0.4995 vs module 0.4502 mm3) |
| k10-all-features | copper inner 1 | 8.154185 | 7.856142 | 3.655099 | 0.025498 | FAIL | outline differs (area 3.655 %; Hausdorff 0.025497559665920166 mm); thickness/volume differs (ref 0.1427 vs module 0.1375 mm3) |
| k10-all-features | copper inner 2 | 7.590041 | 7.314931 | 3.624616 | 0.025498 | FAIL | outline differs (area 3.625 %; Hausdorff 0.025497559665920166 mm); thickness/volume differs (ref 0.1328 vs module 0.1280 mm3) |
| k10-all-features | copper top | 877.724189 | 877.582995 | 0.016086 | 0.025498 | FAIL | outline differs (area 0.016 %; Hausdorff 0.025497559665920166 mm); thickness/volume differs (ref 30.8989 vs module 30.7154 mm3) |
| k10-all-features | mask bottom | 6932.078167 | 6932.067435 | 0.000155 | 0.003018 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 6932.067430786 mm2) |
| k10-all-features | mask top | 6886.382697 | 6886.379827 | 0.000042 | 0.005114 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 6886.379819819 mm2) |
| k10-all-features | silkscreen bottom | 8.815068 | 8.927406 | 1.274381 | 0.018541 | FAIL | outline differs (area 1.274 %; Hausdorff 0.018541412527355305 mm); z range differs |
| k10-all-features | silkscreen top | 54.876944 | 55.498598 | 1.132813 | 0.407445 | FAIL | outline differs (area 1.133 %; Hausdorff 0.40744471665934584 mm); z range differs |
| k10-all-features | board bottom | 6940.631906 | 6940.005345 | 0.009027 | 22.471617 | FAIL | substrate cap boundary or net area differs |
| k10-all-features | board top | 6940.631906 | 6939.848857 | 0.011282 | 22.471617 | FAIL | substrate cap boundary or net area differs |
| k10-castellated | copper bottom | 2.449086 | 2.448691 | 0.016130 | 0.000499 | PASS | copper past the board edge: both sides clipped to the board outline (reference 5.204408 -> 2.449086 mm2, ours 4.898451 -> 2.448691 mm2); rim counts are unclipped; thickness/volume differs (ref 0.0980 vs module 0.0857 mm3) |
| k10-castellated | copper top | 2.449086 | 2.448691 | 0.016130 | 0.000499 | PASS | copper past the board edge: both sides clipped to the board outline (reference 5.204408 -> 2.449086 mm2, ours 4.898451 -> 2.448691 mm2); rim counts are unclipped; thickness/volume differs (ref 0.0980 vs module 0.0857 mm3) |
| k10-castellated | mask bottom | 1495.983460 | 1495.982028 | 0.000096 | 0.003850 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1495.982028232 mm2) |
| k10-castellated | mask top | 1495.983460 | 1495.982028 | 0.000096 | 0.003850 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1495.982028232 mm2) |
| k10-castellated | board bottom | 1498.431197 | 1498.431197 | 0.000000 | 0.000000 | PASS |  |
| k10-castellated | board top | 1498.431197 | 1498.431197 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | copper bottom | 26.770412 | 26.770467 | 0.000203 | 0.000427 | PASS |  |
| k10-copper-shapes | copper top | 151.730661 | 151.851113 | 0.079386 | 0.002402 | PASS |  |
| k10-copper-shapes | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1500.000000000 mm2) |
| k10-copper-shapes | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1500.000000000 mm2) |
| k10-copper-shapes | silkscreen bottom | 0.973151 | 0.985835 | 1.303431 | 0.014127 | FAIL | outline differs (area 1.303 %; Hausdorff 0.014127223881029534 mm); z range differs |
| k10-copper-shapes | silkscreen top | 0.894119 | 0.901559 | 0.832059 | 0.013828 | FAIL | outline differs (area 0.832 %; Hausdorff 0.013828396935714615 mm); z range differs |
| k10-copper-shapes | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-empty-outline | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-empty-outline | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-empty-outline | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-empty-outline | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer-stackup | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-four-layer-stackup | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-four-layer-stackup | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer-stackup | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-four-layer | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-four-layer | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-mask-shapes | mask bottom | 1473.000000 | 1473.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-mask-shapes | mask top | 1357.311641 | 1357.182589 | 0.009508 | 0.005093 | PASS | z range differs |
| k10-mask-shapes | silkscreen bottom | 0.893412 | 0.901577 | 0.913846 | 0.013828 | FAIL | outline differs (area 0.914 %; Hausdorff 0.013827958630377406 mm); z range differs |
| k10-mask-shapes | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-mask-shapes | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-one-track-arc-via | copper bottom | 8.517330 | 8.501865 | 0.181567 | 0.013245 | FAIL | outline differs (area 0.182 %; Hausdorff 0.013245115342353175 mm) |
| k10-one-track-arc-via | copper top | 7.980001 | 7.998890 | 0.236706 | 0.013245 | FAIL | outline differs (area 0.237 %; Hausdorff 0.013245115342353175 mm) |
| k10-one-track-arc-via | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1499.999999084 mm2) |
| k10-one-track-arc-via | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1499.999999084 mm2) |
| k10-one-track-arc-via | board bottom | 1500.000000 | 1499.874727 | 0.008352 | 10.141174 | FAIL | substrate cap boundary or net area differs |
| k10-one-track-arc-via | board top | 1500.000000 | 1499.874727 | 0.008352 | 10.141174 | FAIL | substrate cap boundary or net area differs |
| k10-one-zone | copper bottom | 0.392057 | 0.376592 | 3.944458 | 0.013245 | FAIL | outline differs (area 3.944 %; Hausdorff 0.013245115342353692 mm); thickness/volume differs (ref 0.0137 vs module 0.0132 mm3) |
| k10-one-zone | copper top | 797.808257 | 797.805378 | 0.000361 | 0.013245 | FAIL | outline differs (area 0.000 %; Hausdorff 0.013245115342353692 mm) |
| k10-one-zone | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1499.999997538 mm2) |
| k10-one-zone | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1499.999999084 mm2) |
| k10-one-zone | board bottom | 1500.000000 | 1499.874727 | 0.008352 | 15.000000 | FAIL | substrate cap boundary or net area differs |
| k10-one-zone | board top | 1500.000000 | 1499.874727 | 0.008352 | 15.000000 | FAIL | substrate cap boundary or net area differs |
| k10-outline-shapes | mask bottom | 1436.489520 | 1436.498844 | 0.000649 | 0.003076 | PASS | z range differs |
| k10-outline-shapes | mask top | 1436.489520 | 1436.498844 | 0.000649 | 0.003076 | PASS | z range differs |
| k10-outline-shapes | board bottom | 1436.498847 | 1436.498845 | 0.000000 | 0.000001 | PASS |  |
| k10-outline-shapes | board top | 1436.498847 | 1436.498845 | 0.000000 | 0.000001 | PASS |  |
| k10-oval-drills | copper bottom | 29.416666 | 28.509117 | 3.085151 | 0.025939 | FAIL | outline differs (area 3.085 %; Hausdorff 0.02593913288679312 mm); thickness/volume differs (ref 1.1767 vs module 0.9978 mm3) |
| k10-oval-drills | copper top | 29.416666 | 28.509117 | 3.085151 | 0.025939 | FAIL | outline differs (area 3.085 %; Hausdorff 0.02593913288679312 mm); thickness/volume differs (ref 1.1767 vs module 0.9978 mm3) |
| k10-oval-drills | mask bottom | 1458.570683 | 1458.570671 | 0.000001 | 0.000792 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1458.570671244 mm2) |
| k10-oval-drills | mask top | 1458.570683 | 1458.570671 | 0.000001 | 0.000792 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1458.570671244 mm2) |
| k10-oval-drills | silkscreen bottom | 0.973151 | 0.985835 | 1.303397 | 0.014127 | FAIL | outline differs (area 1.303 %; Hausdorff 0.014127223881033086 mm); z range differs |
| k10-oval-drills | silkscreen top | 0.687169 | 0.901559 | 31.198921 | 0.428719 | FAIL | outline differs (area 31.199 %; Hausdorff 0.4287187526588525 mm); z range differs |
| k10-oval-drills | board bottom | 1487.080807 | 1487.079785 | 0.000069 | 0.000492 | PASS |  |
| k10-oval-drills | board top | 1487.080807 | 1487.079785 | 0.000069 | 0.000492 | PASS |  |
| k10-pad-shapes-turned | copper bottom | 25.142200 | 25.138015 | 0.016648 | 0.005074 | PASS | thickness/volume differs (ref 1.0057 vs module 0.8798 mm3) |
| k10-pad-shapes-turned | copper top | 34.534395 | 34.526023 | 0.024242 | 0.005074 | PASS | thickness/volume differs (ref 1.3814 vs module 1.2084 mm3) |
| k10-pad-shapes-turned | mask bottom | 1474.857800 | 1474.861986 | 0.000284 | 0.005074 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1474.861985496 mm2) |
| k10-pad-shapes-turned | mask top | 1465.466838 | 1465.473977 | 0.000487 | 0.005089 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1465.473976969 mm2) |
| k10-pad-shapes-turned | silkscreen bottom | 1.917687 | 1.932376 | 0.765958 | 0.026128 | FAIL | outline differs (area 0.766 %; Hausdorff 0.026128158564063142 mm); z range differs |
| k10-pad-shapes-turned | silkscreen top | 1.870459 | 1.887393 | 0.905357 | 0.013829 | FAIL | outline differs (area 0.905 %; Hausdorff 0.01382864543083236 mm); z range differs |
| k10-pad-shapes-turned | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-pad-shapes-turned | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-pad-shapes | copper bottom | 3.945358 | 3.876472 | 1.746007 | 0.025498 | FAIL | outline differs (area 1.746 %; Hausdorff 0.025497559665920166 mm); thickness/volume differs (ref 0.1578 vs module 0.1357 mm3) |
| k10-pad-shapes | copper top | 42.906359 | 42.833289 | 0.170301 | 0.025498 | FAIL | outline differs (area 0.170 %; Hausdorff 0.025497559665920166 mm); thickness/volume differs (ref 1.7163 vs module 1.4992 mm3) |
| k10-pad-shapes | mask bottom | 1495.613638 | 1495.621707 | 0.000539 | 0.003852 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1495.621706490 mm2) |
| k10-pad-shapes | mask top | 1456.652637 | 1456.664889 | 0.000841 | 0.005074 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1456.664889058 mm2) |
| k10-pad-shapes | silkscreen top | 0.894119 | 0.901559 | 0.832059 | 0.013828 | FAIL | outline differs (area 0.832 %; Hausdorff 0.013828396935714615 mm); z range differs |
| k10-pad-shapes | board bottom | 1499.498178 | 1499.498152 | 0.000002 | 0.000497 | PASS |  |
| k10-pad-shapes | board top | 1499.498178 | 1499.498152 | 0.000002 | 0.000497 | PASS |  |
| k10-silk-filled | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-silk-filled | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-silk-filled | silkscreen bottom | 26.770412 | 26.770467 | 0.000203 | 0.000427 | PASS | z range differs |
| k10-silk-filled | silkscreen top | 151.730661 | 151.851113 | 0.079386 | 0.002402 | PASS | z range differs |
| k10-silk-filled | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | mask bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-silkscreen | mask top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-silkscreen | silkscreen top | 10.610678 | 10.782412 | 1.618499 | 0.018542 | FAIL | outline differs (area 1.618 %; Hausdorff 0.018541543157340357 mm); z range differs |
| k10-silkscreen | board bottom | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | board top | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-box | copper top | 134.091999 | 134.220456 | 0.095798 | 0.002882 | PASS |  |
| k10-text-box | mask bottom | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-text-box | mask top | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 5400.000000000 mm2) |
| k10-text-box | silkscreen top | 470.956905 | 472.819968 | 0.395591 | 1.609944 | FAIL | outline differs (area 0.396 %; Hausdorff 1.6099444566090142 mm); z range differs |
| k10-text-box | board bottom | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-box | board top | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-vars | copper top | 3.476640 | 3.511123 | 0.991848 | 0.016887 | FAIL | outline differs (area 0.992 %; Hausdorff 0.016886657660819537 mm); thickness/volume differs (ref 0.1217 vs module 0.1229 mm3) |
| k10-text-vars | mask bottom | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS | z range differs |
| k10-text-vars | mask top | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 8000.000000000 mm2) |
| k10-text-vars | silkscreen bottom | 34.710693 | 35.129738 | 1.207252 | 0.025782 | FAIL | outline differs (area 1.207 %; Hausdorff 0.02578176275909527 mm); z range differs |
| k10-text-vars | silkscreen top | 146.945408 | 148.483266 | 1.046551 | 0.034142 | FAIL | outline differs (area 1.047 %; Hausdorff 0.03414230341601865 mm); z range differs |
| k10-text-vars | board bottom | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-vars | board top | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-zone-cutout | copper top | 761.405450 | 761.458056 | 0.006909 | 0.005007 | PASS |  |
| k10-zone-cutout | mask bottom | 1471.684577 | 1471.731810 | 0.003209 | 0.003038 | PASS | z range differs |
| k10-zone-cutout | mask top | 1471.684577 | 1471.731810 | 0.003209 | 0.003038 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1471.731809802 mm2) |
| k10-zone-cutout | board bottom | 1471.731882 | 1471.731810 | 0.000005 | 0.000495 | PASS |  |
| k10-zone-cutout | board top | 1471.731882 | 1471.731810 | 0.000005 | 0.000495 | PASS |  |
| k10-zone-thermal | copper bottom | 1.959995 | 1.883756 | 3.889771 | 0.025498 | FAIL | outline differs (area 3.890 %; Hausdorff 0.025497559665930085 mm); thickness/volume differs (ref 0.0764 vs module 0.0659 mm3) |
| k10-zone-thermal | copper top | 795.056708 | 795.005583 | 0.006430 | 0.025498 | FAIL | outline differs (area 0.006 %; Hausdorff 0.025497559665930085 mm) |
| k10-zone-thermal | mask bottom | 1497.991055 | 1497.991014 | 0.000003 | 0.000499 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1497.991012075 mm2) |
| k10-zone-thermal | mask top | 1497.991055 | 1497.991014 | 0.000003 | 0.000499 | PASS | mask coat partition seams closed within 0.0001 mm (raw area 1497.991012978 mm2) |
| k10-zone-thermal | silkscreen top | 0.636667 | 0.674165 | 5.889788 | 0.127806 | FAIL | outline differs (area 5.890 %; Hausdorff 0.12780606088561183 mm); z range differs |
| k10-zone-thermal | board bottom | 1499.498178 | 1499.372879 | 0.008356 | 14.800128 | FAIL | substrate cap boundary or net area differs |
| k10-zone-thermal | board top | 1499.498178 | 1499.372879 | 0.008356 | 14.800128 | FAIL | substrate cap boundary or net area differs |
### Gerber against our KiCad package

88 PASS / 46 FAIL.

| Board | Layer | Reference mm² | Gerber mm² | Area diff % | Hausdorff mm | Result | Details |
|---|---|---:|---:|---:|---:|---|---|
| bezier-step | copper top 0 | 30.910205 | 30.986726 | 0.247559 | 0.006893 | PASS |  |
| bezier-step | laminate bottom 0 | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-step | laminate top 0 | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-step | mask bottom 0 | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS |  |
| bezier-step | mask top 0 | 12000.000000 | 12000.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| bezier-step | silkscreen top 0 | 30.910205 | 30.986726 | 0.247559 | 0.006893 | PASS |  |
| k10-all-features | copper bottom 0 | 13.095420 | 12.863640 | 1.769937 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-all-features | copper inner Copper In1.Cu | 8.154181 | 7.856142 | 3.655054 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-all-features | copper inner Copper In2.Cu | 7.590056 | 7.314931 | 3.624808 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-all-features | copper top 0 | 877.717600 | 877.582995 | 0.015336 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-all-features | finish bottom 0 | 8.636938 | 8.439098 | 2.290629 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-all-features | finish top 0 | 30.330781 | 30.126707 | 0.672829 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-all-features | laminate bottom 0 | 6940.506650 | 6940.005567 | 0.007220 | 15.811388 | FAIL | overlay boundary or net area differs |
| k10-all-features | laminate top 0 | 6940.506650 | 6939.849097 | 0.009474 | 15.811388 | FAIL | overlay boundary or net area differs |
| k10-all-features | mask bottom 0 | 6932.067650 | 6932.067435 | 0.000003 | 0.000498 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-all-features | mask top 0 | 6886.372133 | 6886.379827 | 0.000112 | 0.005115 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-all-features | silkscreen bottom 0 | 8.815359 | 8.927406 | 1.271045 | 0.018541 | FAIL | overlay boundary or net area differs |
| k10-all-features | silkscreen top 0 | 54.878269 | 55.498598 | 1.130372 | 0.407444 | FAIL | overlay boundary or net area differs |
| k10-castellated | copper bottom 0 | 2.449124 | 2.448691 | 0.017686 | 0.000497 | PASS |  |
| k10-castellated | copper top 0 | 2.449124 | 2.448691 | 0.017686 | 0.000497 | PASS |  |
| k10-castellated | finish bottom 0 | 2.449124 | 2.448691 | 0.017682 | 0.000497 | PASS |  |
| k10-castellated | finish top 0 | 2.449124 | 2.448691 | 0.017682 | 0.000497 | PASS |  |
| k10-castellated | laminate bottom 0 | 1498.431232 | 1498.431253 | 0.000001 | 0.000489 | PASS |  |
| k10-castellated | laminate top 0 | 1498.431232 | 1498.431253 | 0.000001 | 0.000489 | PASS |  |
| k10-castellated | mask bottom 0 | 1495.982073 | 1495.982028 | 0.000003 | 0.000497 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-castellated | mask top 0 | 1495.982073 | 1495.982028 | 0.000003 | 0.000497 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-copper-shapes | copper bottom 0 | 26.718423 | 26.770467 | 0.194786 | 0.002943 | PASS |  |
| k10-copper-shapes | copper top 0 | 151.730661 | 151.851113 | 0.079385 | 0.002402 | PASS |  |
| k10-copper-shapes | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-copper-shapes | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-copper-shapes | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-copper-shapes | silkscreen bottom 0 | 0.972373 | 0.985835 | 1.384467 | 0.014126 | FAIL | overlay boundary or net area differs |
| k10-copper-shapes | silkscreen top 0 | 0.894208 | 0.901559 | 0.821973 | 0.013829 | FAIL | overlay boundary or net area differs |
| k10-empty-outline | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-empty-outline | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-empty-outline | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-empty-outline | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer-stackup | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer-stackup | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer-stackup | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer-stackup | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-four-layer | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-mask-shapes | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-mask-shapes | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-mask-shapes | mask bottom 0 | 1473.000000 | 1473.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-mask-shapes | mask top 0 | 1357.181351 | 1357.182589 | 0.000091 | 0.000497 | PASS |  |
| k10-mask-shapes | silkscreen bottom 0 | 0.893502 | 0.901577 | 0.903735 | 0.013827 | FAIL | overlay boundary or net area differs |
| k10-one-track-arc-via | copper bottom 0 | 8.517330 | 8.501865 | 0.181567 | 0.013245 | FAIL | overlay boundary or net area differs |
| k10-one-track-arc-via | copper top 0 | 7.980200 | 7.998890 | 0.234214 | 0.013245 | FAIL | overlay boundary or net area differs |
| k10-one-track-arc-via | laminate bottom 0 | 1500.000000 | 1499.874744 | 0.008350 | 10.141271 | FAIL | overlay boundary or net area differs |
| k10-one-track-arc-via | laminate top 0 | 1500.000000 | 1499.874744 | 0.008350 | 10.141271 | FAIL | overlay boundary or net area differs |
| k10-one-track-arc-via | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-one-track-arc-via | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-one-zone | copper bottom 0 | 0.392056 | 0.376592 | 3.944442 | 0.013245 | FAIL | overlay boundary or net area differs |
| k10-one-zone | copper top 0 | 797.820843 | 797.805378 | 0.001938 | 0.013245 | FAIL | overlay boundary or net area differs |
| k10-one-zone | laminate bottom 0 | 1500.000000 | 1499.874744 | 0.008350 | 15.000000 | FAIL | overlay boundary or net area differs |
| k10-one-zone | laminate top 0 | 1500.000000 | 1499.874744 | 0.008350 | 15.000000 | FAIL | overlay boundary or net area differs |
| k10-one-zone | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-one-zone | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-outline-shapes | laminate bottom 0 | 1436.498846 | 1436.498844 | 0.000000 | 0.000001 | PASS |  |
| k10-outline-shapes | laminate top 0 | 1436.498846 | 1436.498844 | 0.000000 | 0.000001 | PASS |  |
| k10-outline-shapes | mask bottom 0 | 1436.498846 | 1436.498844 | 0.000000 | 0.000001 | PASS |  |
| k10-outline-shapes | mask top 0 | 1436.498846 | 1436.498844 | 0.000000 | 0.000001 | PASS |  |
| k10-oval-drills | copper bottom 0 | 29.416679 | 28.509117 | 3.085194 | 0.025940 | FAIL | overlay boundary or net area differs |
| k10-oval-drills | copper top 0 | 29.416679 | 28.509117 | 3.085194 | 0.025940 | FAIL | overlay boundary or net area differs |
| k10-oval-drills | finish bottom 0 | 29.416679 | 28.509117 | 3.085195 | 0.025940 | FAIL | overlay boundary or net area differs |
| k10-oval-drills | finish top 0 | 29.416679 | 28.509117 | 3.085195 | 0.025940 | FAIL | overlay boundary or net area differs |
| k10-oval-drills | laminate bottom 0 | 1487.080816 | 1487.079788 | 0.000069 | 0.000493 | PASS |  |
| k10-oval-drills | laminate top 0 | 1487.080816 | 1487.079788 | 0.000069 | 0.000493 | PASS |  |
| k10-oval-drills | mask bottom 0 | 1458.570671 | 1458.570671 | 0.000000 | 0.000488 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-oval-drills | mask top 0 | 1458.570671 | 1458.570671 | 0.000000 | 0.000488 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-oval-drills | silkscreen bottom 0 | 0.972373 | 0.985835 | 1.384429 | 0.014126 | FAIL | overlay boundary or net area differs |
| k10-oval-drills | silkscreen top 0 | 0.686940 | 0.901559 | 31.242746 | 0.428719 | FAIL | overlay boundary or net area differs |
| k10-pad-shapes-turned | copper bottom 0 | 25.142201 | 25.138015 | 0.016650 | 0.005074 | PASS |  |
| k10-pad-shapes-turned | copper top 0 | 34.534397 | 34.526023 | 0.024248 | 0.005075 | PASS |  |
| k10-pad-shapes-turned | finish bottom 0 | 25.142201 | 25.138015 | 0.016650 | 0.005074 | PASS |  |
| k10-pad-shapes-turned | finish top 0 | 34.534397 | 34.526023 | 0.024248 | 0.005075 | PASS |  |
| k10-pad-shapes-turned | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-pad-shapes-turned | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-pad-shapes-turned | mask bottom 0 | 1474.857799 | 1474.861986 | 0.000284 | 0.005074 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-pad-shapes-turned | mask top 0 | 1465.465603 | 1465.473977 | 0.000571 | 0.005075 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-pad-shapes-turned | silkscreen bottom 0 | 1.917856 | 1.932376 | 0.757101 | 0.026128 | FAIL | overlay boundary or net area differs |
| k10-pad-shapes-turned | silkscreen top 0 | 1.870612 | 1.887393 | 0.897114 | 0.013830 | FAIL | overlay boundary or net area differs |
| k10-pad-shapes | copper bottom 0 | 3.945713 | 3.876472 | 1.754842 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-pad-shapes | copper top 0 | 42.906716 | 42.833289 | 0.171132 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-pad-shapes | finish bottom 0 | 3.945713 | 3.876472 | 1.754842 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-pad-shapes | finish top 0 | 42.906716 | 42.833289 | 0.171132 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-pad-shapes | laminate bottom 0 | 1499.498178 | 1499.498178 | 0.000000 | 0.000000 | PASS |  |
| k10-pad-shapes | laminate top 0 | 1499.498178 | 1499.498178 | 0.000000 | 0.000000 | PASS |  |
| k10-pad-shapes | mask bottom 0 | 1495.613282 | 1495.621707 | 0.000563 | 0.003851 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-pad-shapes | mask top 0 | 1456.652278 | 1456.664889 | 0.000866 | 0.005074 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-pad-shapes | silkscreen top 0 | 0.894208 | 0.901559 | 0.821972 | 0.013829 | FAIL | overlay boundary or net area differs |
| k10-silk-filled | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silk-filled | silkscreen bottom 0 | 26.718423 | 26.770467 | 0.194786 | 0.002943 | PASS |  |
| k10-silk-filled | silkscreen top 0 | 151.730661 | 151.851113 | 0.079385 | 0.002402 | PASS |  |
| k10-silkscreen | laminate bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | laminate top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | mask bottom 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | mask top 0 | 1500.000000 | 1500.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-silkscreen | silkscreen top 0 | 10.610854 | 10.782412 | 1.616818 | 0.018541 | FAIL | overlay boundary or net area differs |
| k10-text-box | copper top 0 | 134.091939 | 134.220456 | 0.095842 | 0.002882 | PASS |  |
| k10-text-box | laminate bottom 0 | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-box | laminate top 0 | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-box | mask bottom 0 | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-box | mask top 0 | 5400.000000 | 5400.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-text-box | silkscreen top 0 | 472.256638 | 472.819968 | 0.119285 | 1.609978 | FAIL | overlay boundary or net area differs |
| k10-text-vars | copper top 0 | 3.474049 | 3.511123 | 1.067155 | 0.016886 | FAIL | overlay boundary or net area differs |
| k10-text-vars | laminate bottom 0 | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-vars | laminate top 0 | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-vars | mask bottom 0 | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS |  |
| k10-text-vars | mask top 0 | 8000.000000 | 8000.000000 | 0.000000 | 0.000000 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-text-vars | silkscreen bottom 0 | 34.706971 | 35.129738 | 1.218105 | 0.025781 | FAIL | overlay boundary or net area differs |
| k10-text-vars | silkscreen top 0 | 146.922156 | 148.483266 | 1.062543 | 0.034142 | FAIL | overlay boundary or net area differs |
| k10-zone-cutout | copper top 0 | 761.458056 | 761.458056 | 0.000000 | 0.000000 | PASS |  |
| k10-zone-cutout | laminate bottom 0 | 1471.731882 | 1471.731810 | 0.000005 | 0.000495 | PASS |  |
| k10-zone-cutout | laminate top 0 | 1471.731882 | 1471.731810 | 0.000005 | 0.000495 | PASS |  |
| k10-zone-cutout | mask bottom 0 | 1471.731882 | 1471.731810 | 0.000005 | 0.000495 | PASS |  |
| k10-zone-cutout | mask top 0 | 1471.731882 | 1471.731810 | 0.000005 | 0.000495 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-zone-thermal | copper bottom 0 | 1.960001 | 1.883756 | 3.890025 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-zone-thermal | copper top 0 | 795.082100 | 795.005583 | 0.009624 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-zone-thermal | finish bottom 0 | 1.567944 | 1.507164 | 3.876403 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-zone-thermal | finish top 0 | 1.567944 | 1.507164 | 3.876392 | 0.025497 | FAIL | overlay boundary or net area differs |
| k10-zone-thermal | laminate bottom 0 | 1499.498178 | 1499.372922 | 0.008353 | 14.800000 | FAIL | overlay boundary or net area differs |
| k10-zone-thermal | laminate top 0 | 1499.498178 | 1499.372922 | 0.008353 | 14.800000 | FAIL | overlay boundary or net area differs |
| k10-zone-thermal | mask bottom 0 | 1497.991050 | 1497.991014 | 0.000002 | 0.000498 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-zone-thermal | mask top 0 | 1497.991050 | 1497.991014 | 0.000002 | 0.000498 | PASS | mask coat partition seams closed within 0.0001 mm |
| k10-zone-thermal | silkscreen top 0 | 0.636737 | 0.674165 | 5.878082 | 0.127806 | FAIL | overlay boundary or net area differs |
