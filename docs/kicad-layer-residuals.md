# Remaining KiCad STEP differences

We retain the failures below under the unchanged comparison limits. We summarize the layer comparison in [our layer measurements](kicad-layer-comparison.md). Distances include hole boundaries; coordinates use millimeters, X right and Y up. These measurements do not waive the remaining differences.

| Board | Layer | Hausdorff mm | Net area difference % | Worst direction | Worst reference/package boundary points |
|---|---|---:|---:|---|---|
| embedded-font | silkscreen top | 0.014991318 | 0.045282 | module to reference | (117.611161, -108.689147) → (117.610240, -108.704110) |
| k10-all-features | silkscreen bottom | 0.020832059 | 0.061274 | reference to module | (132.374520, -158.604761) → (132.395352, -158.604761) |
| k10-all-features | silkscreen top | 0.027079101 | 0.269695 | reference to module | (170.553765, -164.536731) → (170.553765, -164.509652) |
| k10-copper-shapes | silkscreen bottom | 0.020832916 | 0.400899 | reference to module | (137.762814, -121.140817) → (137.752397, -121.158859) |
| k10-copper-shapes | silkscreen top | 0.007991575 | 0.842183 | reference to module | (119.177765, -122.635216) → (119.181339, -122.628068) |
| k10-dnp | silkscreen top | 0.027079101 | 0.744731 | reference to module | (130.553765, -110.536731) → (130.553765, -110.509652) |
| k10-footprint-zone | silkscreen bottom | 0.020832916 | 0.017619 | reference to module | (135.762814, -114.140817) → (135.752397, -114.158859) |
| k10-footprint-zone | silkscreen top | 0.019422925 | 1.172022 | reference to module | (112.390372, -115.684775) → (112.390372, -115.665352) |
| k10-mask-shapes | silkscreen bottom | 0.007991934 | 0.760537 | reference to module | (140.017795, -122.743758) → (140.024464, -122.739355) |
| k10-model-placements | silkscreen bottom | 0.020832059 | 0.703201 | reference to module | (124.374520, -115.634999) → (124.395352, -115.634999) |
| k10-model-placements | silkscreen top | 0.027079101 | 0.602802 | reference to module | (138.584003, -115.536731) → (138.584003, -115.509652) |
| k10-one-bottom-resistor | silkscreen bottom | 0.007990530 | 0.934812 | reference to module | (125.030454, -114.642947) → (125.023307, -114.639374) |
| k10-one-resistor | silkscreen top | 0.013665390 | 1.013503 | reference to module | (124.879848, -114.651880) → (124.866183, -114.651880) |
| k10-one-thru-hole-pads | silkscreen top | 0.013281413 | 1.082370 | reference to module | (124.342003, -115.640831) → (124.337803, -115.628232) |
| k10-oval-drills | silkscreen bottom | 0.020832916 | 0.397421 | reference to module | (124.762814, -121.140817) → (124.752397, -121.158859) |
| k10-oval-drills | silkscreen top | 0.007991575 | 0.725259 | reference to module | (124.177765, -110.635216) → (124.181339, -110.628068) |
| k10-pad-shapes-turned | silkscreen bottom | 0.019422159 | 0.888674 | reference to module | (138.684774, -119.400100) → (138.665352, -119.400100) |
| k10-pad-shapes-turned | silkscreen top | 0.007991575 | 0.779839 | reference to module | (109.177765, -108.635216) → (109.181339, -108.628068) |
| k10-pad-shapes | silkscreen top | 0.007991575 | 0.842177 | reference to module | (124.177765, -115.635216) → (124.181339, -115.628068) |
| k10-padstack | silkscreen bottom | 0.025272234 | 0.819922 | reference to module | (124.347245, -121.214380) → (124.347245, -121.239652) |
| k10-padstack | silkscreen top | 0.007991575 | 0.842179 | reference to module | (124.177765, -112.635216) → (124.181339, -112.628068) |
| k10-silkscreen | silkscreen top | 0.016620543 | 0.058787 | reference to module | (133.097114, -121.895569) → (133.080493, -121.895569) |
| k10-text-vars | copper top | 0.016954658 | 0.991350 | reference to module | (109.316416, -159.800415) → (109.316416, -159.783460) |
| k10-text-vars | silkscreen bottom | 0.025272234 | 0.276744 | reference to module | (169.528673, -149.214380) → (169.528673, -149.239652) |
| k10-text-vars | silkscreen top | 0.034268372 | 0.511102 | reference to module | (164.563360, -125.761353) → (164.529092, -125.761229) |
| k10-zone-thermal | silkscreen top | 0.013281413 | 1.082372 | reference to module | (114.342003, -115.640831) → (114.337803, -115.628232) |
| model-placements | silkscreen bottom | 0.021755634 | 0.124698 | reference to module | (124.362229, -115.634999) → (124.383984, -115.635097) |
| model-placements | silkscreen top | 0.028125537 | 0.194841 | reference to module | (138.583788, -115.533411) → (138.583895, -115.505285) |
| one-resistor | silkscreen top | 0.012819674 | 0.460982 | reference to module | (124.875476, -114.643710) → (124.862656, -114.643616) |
| one-thru-hole-pads | silkscreen top | 0.012390754 | 0.449904 | reference to module | (124.340570, -115.628896) → (124.336734, -115.617114) |
| pad-arcs | copper top | 1.100481520 | 14.181734 | module to reference | (118.928394, -108.980094) → (118.175063, -108.177877) |
| pad-arcs | silkscreen bottom | 0.018648473 | 0.298840 | reference to module | (144.672614, -121.399832) → (144.653966, -121.399727) |
| pad-shapes-turned | silkscreen bottom | 0.018648473 | 0.298840 | reference to module | (138.672614, -119.399832) → (138.653966, -119.399727) |
| silkscreen | silkscreen top | 0.016620543 | 0.058787 | reference to module | (133.097114, -121.895569) → (133.080493, -121.895569) |
| stk-4layer-nostack | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-4layer | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-6layer | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-asym-cu | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-mismatch-sum1.2-gen1.6 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-mismatch-sum1.6-gen2.0 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T0.4 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T0.6 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T0.8 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T1.0 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T1.2 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T1.6 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T2.0 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T2.4 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| stk-nostack-T3.2 | silkscreen bottom | 0.017142996 | 0.893867 | reference to module | (109.540898, -124.507957) → (109.540898, -124.525100) |
| text-justify | silkscreen bottom | 0.005836679 | 0.518183 | module to reference | (161.661909, -515.594979) → (161.658520, -515.599731) |
| text-justify | silkscreen top | 0.016424000 | 0.353815 | module to reference | (165.459460, -449.622204) → (165.459460, -449.638628) |
| text-knockout | silkscreen bottom | 0.010814289 | 0.171392 | reference to module | (324.208409, -385.955815) → (324.203634, -385.946112) |
| text-knockout | silkscreen top | 0.019794634 | 0.276749 | reference to module | (328.428362, -264.958311) → (328.418547, -264.941122) |
| text-plain | silkscreen bottom | 0.019660973 | 0.263603 | reference to module | (324.061170, -386.678078) → (324.061265, -386.658417) |
| text-plain | silkscreen top | 0.013888182 | 0.430549 | reference to module | (115.614550, -384.699810) → (115.614453, -384.713698) |
| text-strings | silkscreen top | 0.054544334 | 0.429259 | reference to module | (182.493107, -233.048266) → (182.493107, -232.993722) |
| text-knockout | silkscreen top | 0.071642544 | 0.252610 | reference to module | (175.664071, -385.390568) → (175.735714, -385.390568) |
| text-plain | silkscreen top | 0.071642047 | 0.239590 | reference to module | (175.664072, -385.374745) → (175.735714, -385.374745) |
| user-like-edge | silkscreen bottom | 0.019112426 | 0.301156 | reference to module | (139.507260, -132.931242) → (139.507151, -132.950354) |
| user-like-edge | silkscreen top | 0.019218582 | 0.004696 | reference to module | (110.463682, -127.361159) → (110.463572, -127.380377) |
| user-like | silkscreen bottom | 0.019112426 | 0.301156 | reference to module | (139.507260, -132.931242) → (139.507151, -132.950354) |
| user-like | silkscreen top | 0.019218582 | 0.004696 | reference to module | (110.463682, -127.361159) → (110.463572, -127.380377) |
| zone-thermal | silkscreen top | 0.012390754 | 0.449924 | reference to module | (114.340570, -115.628896) → (114.336734, -115.617114) |

The bottom silkscreen rows of k10-copper-shapes, k10-oval-drills, k10-footprint-zone and k10-mask-shapes hold one text each: the Reference "U2" or "U1" at 150 on a flipped footprint. KiCad draws a footprint text past a quarter turn turned upright ([text metrics](kicad-text-metrics.md), "Footprint texts read upright"); we now do the same, which brought these rows from 0.33 to 0.37 mm down to the glyph residuals left: 0.0208 mm at the same place in the glyph as the bottom rows of k10-all-features and k10-model-placements, and on k10-mask-shapes a net ink area 0.76 % low, as on the KiCad 10 top rows with the same text. The smaller KiCad 10 bottom rows (k10-padstack, k10-text-vars, k10-model-placements, k10-pad-shapes-turned, k10-one-bottom-resistor) are glyph shape too, not placement: on k10-padstack, for example, every glyph sits where KiCad puts it and only one arm of the mirrored "U" ends 0.024 mm lower than KiCad's.

We still see fitted glyph-join curves, custom-pad ring fragments, offset fits, and outer pad rims counted at two package heights. See [the geometry measurements](kicad-padstack-zone.md), [ink findings](kicad-ink-findings.md), and [copper rims](kicad-copper-rims.md) for their measured causes.

| Remaining circular-edge rows | Count |
|---|---:|
| copper | 29 |
| mask | 3 |
| silkscreen | 80 |
