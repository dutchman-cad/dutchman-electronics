> **Provisional experiment, not validation of the retained code.** This completed run includes the rejected copper-text capsule change and predates the custom-pad mask precision fix. It reports 247 PASS / 55 FAIL across 302 rows. The final retained-code run was lost when gd90-1 restarted and `/tmp/kcmp` disappeared. No final comparison count is available. Acceptance thresholds are unchanged.

# KiCad STEP layers vs Dutchman Electronics overlays

Outline PASS (silk/copper/mask): two-sided boundary Hausdorff <= 0.01 mm AND absolute net area difference <= 0.5% of KiCad area. Thin ink makes symmetric-difference percentages sensitive to invisible edge shifts; that diagnostic stays visible. Hausdorff uses adaptive boundary refinement with a certified 0.0000001 mm error bound on the tessellated outlines (reference arc chord error 0.0005 mm); P99 is the larger directional 99th percentile of equal arc-length samples. Missing layers still fail. Z, volume, rims and per-text rules are unchanged.


## Pass/fail per board

| board | layers PASS | layers FAIL | rim (circular edge) FAIL | KiCad flags used / error |
|---|---|---|---|---|
| embedded-font | 2 | 1 | 1 | 3 layer row(s) |
| empty-outline | 2 | 0 | 0 | 2 layer row(s) |
| four-layer | 2 | 0 | 0 | 2 layer row(s) |
| four-layer-stackup | 2 | 0 | 0 | 2 layer row(s) |
| k10-all-features | 6 | 2 | 5 | 8 layer row(s) |
| k10-empty-outline | 2 | 0 | 0 | 2 layer row(s) |
| k10-four-layer | 2 | 0 | 0 | 2 layer row(s) |
| k10-four-layer-stackup | 2 | 0 | 0 | 2 layer row(s) |
| k10-model-placements | 4 | 2 | 2 | 6 layer row(s) |
| k10-one-bottom-resistor | 3 | 1 | 1 | 4 layer row(s) |
| k10-one-resistor | 3 | 1 | 1 | 4 layer row(s) |
| k10-one-thru-hole-pads | 4 | 1 | 3 | 5 layer row(s) |
| k10-one-track-arc-via | 4 | 0 | 0 | 4 layer row(s) |
| k10-one-zone | 4 | 0 | 0 | 4 layer row(s) |
| k10-outline-shapes | 2 | 0 | 0 | 2 layer row(s) |
| k10-pad-shapes | 4 | 1 | 3 | 5 layer row(s) |
| k10-pad-shapes-turned | 4 | 2 | 4 | 6 layer row(s) |
| k10-silkscreen | 2 | 1 | 1 | 3 layer row(s) |
| k10-text-vars | 2 | 3 | 3 | 5 layer row(s) |
| k10-via-default-open | 6 | 0 | 0 | 6 layer row(s) |
| k10-via-tenting-spans | 6 | 0 | 0 | 6 layer row(s) |
| k10-zone-cutout | 3 | 0 | 0 | 3 layer row(s) |
| k10-zone-thermal | 4 | 1 | 3 | 5 layer row(s) |
| model-placements | 4 | 2 | 2 | 6 layer row(s) |
| one-bottom-resistor | 4 | 0 | 1 | 4 layer row(s) |
| one-resistor | 3 | 1 | 1 | 4 layer row(s) |
| one-thru-hole-pads | 4 | 1 | 3 | 5 layer row(s) |
| one-track-arc-via | 4 | 0 | 0 | 4 layer row(s) |
| one-zone | 4 | 0 | 0 | 4 layer row(s) |
| outline-shapes | 2 | 0 | 0 | 2 layer row(s) |
| pad-arcs | 2 | 4 | 5 | 6 layer row(s) |
| pad-shapes | 5 | 0 | 3 | 5 layer row(s) |
| pad-shapes-turned | 5 | 1 | 4 | 6 layer row(s) |
| rims-via-no | 4 | 0 | 0 | 4 layer row(s) |
| rims-via-yes | 4 | 0 | 0 | 4 layer row(s) |
| rims-zone-large | 3 | 0 | 0 | 3 layer row(s) |
| rims-zone-small | 3 | 0 | 0 | 3 layer row(s) |
| silkscreen | 2 | 1 | 1 | 3 layer row(s) |
| stk-4layer | 7 | 1 | 2 | 8 layer row(s) |
| stk-4layer-nostack | 7 | 1 | 2 | 8 layer row(s) |
| stk-6layer | 9 | 1 | 2 | 10 layer row(s) |
| stk-asym-cu | 5 | 1 | 2 | 6 layer row(s) |
| stk-mismatch-sum1.2-gen1.6 | 5 | 1 | 2 | 6 layer row(s) |
| stk-mismatch-sum1.6-gen2.0 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T0.4 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T0.6 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T0.8 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T1.0 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T1.2 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T1.6 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T2.0 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T2.4 | 5 | 1 | 2 | 6 layer row(s) |
| stk-nostack-T3.2 | 5 | 1 | 2 | 6 layer row(s) |
| text-justify | 2 | 2 | 2 | 4 layer row(s) |
| text-knockout | 2 | 2 | 2 | 4 layer row(s) |
| text-plain | 2 | 2 | 2 | 4 layer row(s) |
| text-strings | 2 | 1 | 1 | 3 layer row(s) |
| text-sweep-knockout | 2 | 1 | 1 | 3 layer row(s) |
| text-sweep-plain | 2 | 1 | 1 | 3 layer row(s) |
| user-like | 4 | 2 | 4 | 6 layer row(s) |
| user-like-edge | 4 | 2 | 4 | 6 layer row(s) |
| via-default-open | 6 | 0 | 0 | 6 layer row(s) |
| via-tenting-spans | 6 | 0 | 0 | 6 layer row(s) |
| zone-thermal | 4 | 1 | 3 | 5 layer row(s) |

## Failure causes, grouped (count of board x layer rows)

- **rims: KiCad circles vs module polylines [silkscreen]**: 70: embedded-font silkscreen top, k10-all-features silkscreen bottom, k10-all-features silkscreen top, k10-model-placements silkscreen bottom, k10-model-placements silkscreen top, k10-one-bottom-resistor silkscreen bottom ...
- **rims: KiCad circles vs module polylines [copper]**: 25: k10-all-features copper bottom, k10-all-features copper top, k10-one-thru-hole-pads copper bottom, k10-one-thru-hole-pads copper top, k10-pad-shapes copper bottom, k10-pad-shapes copper top ...
- **outline differs (area 0.894 % [silkscreen]**: 15: stk-4layer silkscreen bottom, stk-4layer-nostack silkscreen bottom, stk-6layer silkscreen bottom, stk-asym-cu silkscreen bottom, stk-mismatch-sum1.2-gen1.6 silkscreen bottom, stk-mismatch-sum1.6-gen2.0 silkscreen bottom ...
- **Hausdorff 0.017142996262279553 mm) [silkscreen]**: 15: stk-4layer silkscreen bottom, stk-4layer-nostack silkscreen bottom, stk-6layer silkscreen bottom, stk-asym-cu silkscreen bottom, stk-mismatch-sum1.2-gen1.6 silkscreen bottom, stk-mismatch-sum1.6-gen2.0 silkscreen bottom ...
- **rims: KiCad circles vs module polylines [mask]**: 2: k10-all-features mask top, pad-arcs mask top
- **outline differs (area 1.082 % [silkscreen]**: 2: k10-one-thru-hole-pads silkscreen top, k10-zone-thermal silkscreen top
- **Hausdorff 0.01328141266653935 mm) [silkscreen]**: 2: k10-one-thru-hole-pads silkscreen top, k10-zone-thermal silkscreen top
- **Hausdorff 0.007991575243719485 mm) [silkscreen]**: 2: k10-pad-shapes silkscreen top, k10-pad-shapes-turned silkscreen top
- **outline differs (area 0.024 % [silkscreen]**: 2: k10-silkscreen silkscreen top, silkscreen silkscreen top
- **Hausdorff 0.016620543157358728 mm) [silkscreen]**: 2: k10-silkscreen silkscreen top, silkscreen silkscreen top
- **thickness/volume differs [copper]**: 2: k10-text-vars copper top, pad-arcs copper top
- **outline differs (area 0.450 % [silkscreen]**: 2: one-thru-hole-pads silkscreen top, zone-thermal silkscreen top
- **Hausdorff 0.012390754125171757 mm) [silkscreen]**: 2: one-thru-hole-pads silkscreen top, zone-thermal silkscreen top
- **outline differs (area 0.001 % [mask]**: 2: pad-arcs mask bottom, pad-arcs mask top
- **outline differs (area 0.299 % [silkscreen]**: 2: pad-arcs silkscreen bottom, pad-shapes-turned silkscreen bottom
- **Hausdorff 0.018648472597625775 mm) [silkscreen]**: 2: pad-arcs silkscreen bottom, pad-shapes-turned silkscreen bottom
- **outline differs (area 0.301 % [silkscreen]**: 2: user-like silkscreen bottom, user-like-edge silkscreen bottom
- **Hausdorff 0.019112426243021678 mm) [silkscreen]**: 2: user-like silkscreen bottom, user-like-edge silkscreen bottom
- **outline differs (area 0.005 % [silkscreen]**: 2: user-like silkscreen top, user-like-edge silkscreen top
- **Hausdorff 0.019218582106777227 mm) [silkscreen]**: 2: user-like silkscreen top, user-like-edge silkscreen top
- **outline differs (area 0.045 % [silkscreen]**: 1: embedded-font silkscreen top
- **Hausdorff 0.014991317820652699 mm) [silkscreen]**: 1: embedded-font silkscreen top
- **outline differs (area 0.061 % [silkscreen]**: 1: k10-all-features silkscreen bottom
- **Hausdorff 0.020832058915999593 mm) [silkscreen]**: 1: k10-all-features silkscreen bottom
- **outline differs (area 0.340 % [silkscreen]**: 1: k10-all-features silkscreen top
- **Hausdorff 0.021524126659949242 mm) [silkscreen]**: 1: k10-all-features silkscreen top
- **outline differs (area 0.703 % [silkscreen]**: 1: k10-model-placements silkscreen bottom
- **Hausdorff 0.020832058916013804 mm) [silkscreen]**: 1: k10-model-placements silkscreen bottom
- **outline differs (area 0.603 % [silkscreen]**: 1: k10-model-placements silkscreen top
- **Hausdorff 0.027079100725089233 mm) [silkscreen]**: 1: k10-model-placements silkscreen top
- **outline differs (area 0.935 % [silkscreen]**: 1: k10-one-bottom-resistor silkscreen bottom
- **Hausdorff 0.007990530287781402 mm) [silkscreen]**: 1: k10-one-bottom-resistor silkscreen bottom
- **outline differs (area 1.014 % [silkscreen]**: 1: k10-one-resistor silkscreen top
- **Hausdorff 0.01366539009931955 mm) [silkscreen]**: 1: k10-one-resistor silkscreen top
- **outline differs (area 0.842 % [silkscreen]**: 1: k10-pad-shapes silkscreen top
- **outline differs (area 0.889 % [silkscreen]**: 1: k10-pad-shapes-turned silkscreen bottom
- **Hausdorff 0.01942215856405483 mm) [silkscreen]**: 1: k10-pad-shapes-turned silkscreen bottom
- **outline differs (area 0.780 % [silkscreen]**: 1: k10-pad-shapes-turned silkscreen top
- **outline differs (area 0.602 % [copper]**: 1: k10-text-vars copper top
- **Hausdorff 0.018875657660800016 mm) [copper]**: 1: k10-text-vars copper top
- **outline differs (area 0.249 % [silkscreen]**: 1: k10-text-vars silkscreen bottom
- **Hausdorff 0.025272233918116168 mm) [silkscreen]**: 1: k10-text-vars silkscreen bottom
- **outline differs (area 0.488 % [silkscreen]**: 1: k10-text-vars silkscreen top
- **Hausdorff 0.034268371935182645 mm) [silkscreen]**: 1: k10-text-vars silkscreen top
- **outline differs (area 0.125 % [silkscreen]**: 1: model-placements silkscreen bottom
- **Hausdorff 0.021755634161436742 mm) [silkscreen]**: 1: model-placements silkscreen bottom
- **outline differs (area 0.195 % [silkscreen]**: 1: model-placements silkscreen top
- **Hausdorff 0.028125537355210485 mm) [silkscreen]**: 1: model-placements silkscreen top
- **outline differs (area 0.461 % [silkscreen]**: 1: one-resistor silkscreen top
- **Hausdorff 0.012819674077361103 mm) [silkscreen]**: 1: one-resistor silkscreen top
- **outline differs (area 14.180 % [copper]**: 1: pad-arcs copper top
- **Hausdorff 1.1004815197051738 mm) [copper]**: 1: pad-arcs copper top
- **Hausdorff 0.010136595996570776 mm) [mask]**: 1: pad-arcs mask bottom
- **Hausdorff 0.01013659599656828 mm) [mask]**: 1: pad-arcs mask top
- **outline differs (area 0.518 % [silkscreen]**: 1: text-justify silkscreen bottom
- **Hausdorff 0.005836679278536321 mm) [silkscreen]**: 1: text-justify silkscreen bottom
- **outline differs (area 0.354 % [silkscreen]**: 1: text-justify silkscreen top
- **Hausdorff 0.01642399999997224 mm) [silkscreen]**: 1: text-justify silkscreen top
- **outline differs (area 0.171 % [silkscreen]**: 1: text-knockout silkscreen bottom
- **Hausdorff 0.010814288595638573 mm) [silkscreen]**: 1: text-knockout silkscreen bottom
- **outline differs (area 0.277 % [silkscreen]**: 1: text-knockout silkscreen top
- **Hausdorff 0.019794634056097257 mm) [silkscreen]**: 1: text-knockout silkscreen top
- **outline differs (area 0.264 % [silkscreen]**: 1: text-plain silkscreen bottom
- **Hausdorff 0.019660972807251542 mm) [silkscreen]**: 1: text-plain silkscreen bottom
- **outline differs (area 0.431 % [silkscreen]**: 1: text-plain silkscreen top
- **Hausdorff 0.013888181547451722 mm) [silkscreen]**: 1: text-plain silkscreen top
- **outline differs (area 0.429 % [silkscreen]**: 1: text-strings silkscreen top
- **Hausdorff 0.05454433445501649 mm) [silkscreen]**: 1: text-strings silkscreen top
- **outline differs (area 0.253 % [silkscreen]**: 1: text-sweep-knockout silkscreen top
- **Hausdorff 0.07164254445692107 mm) [silkscreen]**: 1: text-sweep-knockout silkscreen top
- **outline differs (area 0.240 % [silkscreen]**: 1: text-sweep-plain silkscreen top
- **Hausdorff 0.07164204736284319 mm) [silkscreen]**: 1: text-sweep-plain silkscreen top

## Per-layer table

| board | layer | KiCad | area KiCad mm2 | area module mm2 | sym diff % of KiCad | area diff % | Hausdorff mm | edge P99 mm | z KiCad | z module | vol diff % | circular edges KiCad / module arcs (module polyline circles) | rims | result | cause |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| embedded-font | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| embedded-font | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| embedded-font | silkscreen top | flat faces | 20.827 | 20.837 | 1.367 | 0.045 | 0.014991 | 0.007983 | 1.5850..1.5850 | 1.5850..1.5850 | - | 42 / 0 (0) | FAIL | FAIL | outline differs (area 0.045 %; Hausdorff 0.014991317820652699 mm) |
| empty-outline | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| empty-outline | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| four-layer | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| four-layer | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.1600..1.1600 | 1.1600..1.1600 | - | 0 / 0 (0) | PASS | PASS |  |
| four-layer-stackup | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| four-layer-stackup | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-all-features | copper bottom | solids | 9.696 | 9.724 | 0.305 | 0.292 | 0.003391 | 0.002788 | -0.0400..0.0000 | -0.0400..0.0000 | 0.23 | 16 / 19 (17) | FAIL | PASS |  |
| k10-all-features | copper inner 1 | solids | 6.052 | 6.052 | 0.016 | 0.000 | 0.000477 | 0.000343 | 1.2925..1.3100 | 1.2925..1.3100 | -0.09 | 20 / 20 (20) | PASS | PASS |  |
| k10-all-features | copper inner 2 | solids | 5.488 | 5.488 | 0.016 | 0.000 | 0.000373 | 0.000344 | 0.2000..0.2175 | 0.2000..0.2175 | -0.08 | 16 / 16 (16) | PASS | PASS |  |
| k10-all-features | copper top | solids | 829.226 | 829.373 | 0.019 | 0.018 | 0.005142 | 0.004939 | 1.5100..1.5500 | 1.5100..1.5500 | -0.08 | 46 / 60 (24) | FAIL | PASS |  |
| k10-all-features | mask bottom | flat faces | 6936.703 | 6936.692 | 0.001 | 0.000 | 0.003048 | 0.002753 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 9 / 9 (4) | PASS | PASS |  |
| k10-all-features | mask top | flat faces | 6915.420 | 6915.427 | 0.001 | 0.000 | 0.006372 | 0.002904 | 1.5600..1.5600 | 1.5600..1.5600 | - | 21 / 20 (5) | FAIL | PASS |  |
| k10-all-features | silkscreen bottom | flat faces | 8.815 | 8.810 | 1.729 | 0.061 | 0.020832 | 0.015113 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 92 / 139 (0) | FAIL | FAIL | outline differs (area 0.061 %; Hausdorff 0.020832058915999593 mm) |
| k10-all-features | silkscreen top | flat faces | 44.653 | 44.502 | 1.215 | 0.340 | 0.021524 | 0.007187 | 1.5850..1.5850 | 1.5850..1.5850 | - | 243 / 371 (3) | FAIL | FAIL | outline differs (area 0.340 %; Hausdorff 0.021524126659949242 mm) |
| k10-empty-outline | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-empty-outline | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-four-layer | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-four-layer | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.1600..1.1600 | 1.1600..1.1600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-four-layer-stackup | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-four-layer-stackup | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-model-placements | copper bottom | solids | 4.400 | 4.400 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | 0.00 | 0 / 0 (0) | PASS | PASS |  |
| k10-model-placements | copper top | solids | 4.400 | 4.400 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 0 / 0 (0) | PASS | PASS |  |
| k10-model-placements | mask bottom | flat faces | 1495.600 | 1495.600 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-model-placements | mask top | flat faces | 1495.600 | 1495.600 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-model-placements | silkscreen bottom | flat faces | 1.869 | 1.856 | 1.572 | 0.703 | 0.020832 | 0.017736 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 17 / 36 (0) | FAIL | FAIL | outline differs (area 0.703 %; Hausdorff 0.020832058916013804 mm) |
| k10-model-placements | silkscreen top | flat faces | 1.912 | 1.901 | 2.068 | 0.603 | 0.027079 | 0.022290 | 1.5850..1.5850 | 1.5850..1.5850 | - | 23 / 51 (0) | FAIL | FAIL | outline differs (area 0.603 %; Hausdorff 0.027079100725089233 mm) |
| k10-one-bottom-resistor | copper bottom | solids | 1.710 | 1.710 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | 0.00 | 0 / 0 (0) | PASS | PASS |  |
| k10-one-bottom-resistor | mask bottom | flat faces | 1498.290 | 1498.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-one-bottom-resistor | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-one-bottom-resistor | silkscreen bottom | flat faces | 1.002 | 0.992 | 1.292 | 0.935 | 0.007991 | 0.007180 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 10 / 21 (0) | FAIL | FAIL | outline differs (area 0.935 %; Hausdorff 0.007990530287781402 mm) |
| k10-one-resistor | copper top | solids | 1.710 | 1.710 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 0 / 0 (0) | PASS | PASS |  |
| k10-one-resistor | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-one-resistor | mask top | flat faces | 1498.290 | 1498.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-one-resistor | silkscreen top | flat faces | 1.003 | 0.992 | 1.378 | 1.014 | 0.013665 | 0.008472 | 1.5850..1.5850 | 1.5850..1.5850 | - | 10 / 21 (0) | FAIL | FAIL | outline differs (area 1.014 %; Hausdorff 0.01366539009931955 mm) |
| k10-one-thru-hole-pads | copper bottom | solids | 3.772 | 3.772 | 0.026 | 0.000 | 0.000373 | 0.000359 | -0.0400..0.0000 | -0.0400..0.0000 | -0.04 | 5 / 10 (6) | FAIL | PASS |  |
| k10-one-thru-hole-pads | copper top | solids | 3.772 | 3.772 | 0.026 | 0.000 | 0.000373 | 0.000359 | 1.5100..1.5500 | 1.5100..1.5500 | -0.04 | 5 / 10 (6) | FAIL | PASS |  |
| k10-one-thru-hole-pads | mask bottom | flat faces | 1491.940 | 1491.940 | 0.000 | 0.000 | 0.000002 | 0.000001 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 4 / 4 (2) | PASS | PASS |  |
| k10-one-thru-hole-pads | mask top | flat faces | 1491.940 | 1491.940 | 0.000 | 0.000 | 0.000002 | 0.000001 | 1.5600..1.5600 | 1.5600..1.5600 | - | 4 / 4 (2) | PASS | PASS |  |
| k10-one-thru-hole-pads | silkscreen top | flat faces | 0.637 | 0.630 | 2.130 | 1.082 | 0.013281 | 0.012275 | 1.5850..1.5850 | 1.5850..1.5850 | - | 8 / 15 (0) | FAIL | FAIL | outline differs (area 1.082 %; Hausdorff 0.01328141266653935 mm) |
| k10-one-track-arc-via | copper bottom | solids | 8.517 | 8.517 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0350..0.0000 | -0.0350..0.0000 | -0.01 | 4 / 4 (2) | PASS | PASS |  |
| k10-one-track-arc-via | copper top | solids | 7.980 | 8.014 | 0.431 | 0.431 | 0.005116 | 0.005058 | 1.5100..1.5450 | 1.5100..1.5450 | 0.41 | 8 / 8 (2) | PASS | PASS |  |
| k10-one-track-arc-via | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-one-track-arc-via | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-one-zone | copper bottom | solids | 0.392 | 0.392 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 2 / 2 (2) | PASS | PASS |  |
| k10-one-zone | copper top | solids | 797.808 | 797.821 | 0.002 | 0.002 | 0.005007 | 0.003845 | 1.5100..1.5450 | 1.5100..1.5450 | 0.00 | 7 / 7 (4) | PASS | PASS |  |
| k10-one-zone | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-one-zone | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-outline-shapes | mask bottom | flat faces | 1436.490 | 1436.499 | 0.003 | 0.001 | 0.003076 | 0.002864 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 2 / 2 (1) | PASS | PASS |  |
| k10-outline-shapes | mask top | flat faces | 1436.490 | 1436.499 | 0.003 | 0.001 | 0.003076 | 0.002864 | 1.5600..1.5600 | 1.5600..1.5600 | - | 2 / 2 (1) | PASS | PASS |  |
| k10-pad-shapes | copper bottom | solids | 3.945 | 3.946 | 0.041 | 0.009 | 0.003850 | 0.001178 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 4 (2) | FAIL | PASS |  |
| k10-pad-shapes | copper top | solids | 42.906 | 42.907 | 0.004 | 0.001 | 0.003850 | 0.000381 | 1.5100..1.5500 | 1.5100..1.5500 | -0.01 | 12 / 24 (2) | FAIL | PASS |  |
| k10-pad-shapes | mask bottom | flat faces | 1495.614 | 1495.622 | 0.001 | 0.001 | 0.003853 | 0.002705 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 1 / 1 (0) | PASS | PASS |  |
| k10-pad-shapes | mask top | flat faces | 1456.653 | 1456.663 | 0.001 | 0.001 | 0.003853 | 0.002107 | 1.5600..1.5600 | 1.5600..1.5600 | - | 11 / 11 (0) | PASS | PASS |  |
| k10-pad-shapes | silkscreen top | flat faces | 0.894 | 0.887 | 1.364 | 0.842 | 0.007992 | 0.007245 | 1.5850..1.5850 | 1.5850..1.5850 | - | 10 / 17 (0) | FAIL | FAIL | outline differs (area 0.842 %; Hausdorff 0.007991575243719485 mm) |
| k10-pad-shapes-turned | copper bottom | solids | 25.142 | 25.142 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 4 (0) | FAIL | PASS |  |
| k10-pad-shapes-turned | copper top | solids | 34.534 | 34.534 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 4 / 8 (0) | FAIL | PASS |  |
| k10-pad-shapes-turned | mask bottom | flat faces | 1474.858 | 1474.860 | 0.000 | 0.000 | 0.002378 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 2 / 2 (0) | PASS | PASS |  |
| k10-pad-shapes-turned | mask top | flat faces | 1465.467 | 1465.470 | 0.000 | 0.000 | 0.004771 | 0.000669 | 1.5600..1.5600 | 1.5600..1.5600 | - | 4 / 4 (0) | PASS | PASS |  |
| k10-pad-shapes-turned | silkscreen bottom | flat faces | 1.918 | 1.901 | 1.450 | 0.889 | 0.019422 | 0.007778 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 24 / 50 (0) | FAIL | FAIL | outline differs (area 0.889 %; Hausdorff 0.01942215856405483 mm) |
| k10-pad-shapes-turned | silkscreen top | flat faces | 1.870 | 1.856 | 1.364 | 0.780 | 0.007992 | 0.007319 | 1.5850..1.5850 | 1.5850..1.5850 | - | 21 / 45 (0) | FAIL | FAIL | outline differs (area 0.780 %; Hausdorff 0.007991575243719485 mm) |
| k10-silkscreen | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-silkscreen | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-silkscreen | silkscreen top | flat faces | 10.611 | 10.613 | 0.633 | 0.024 | 0.016621 | 0.003131 | 1.5850..1.5850 | 1.5850..1.5850 | - | 30 / 40 (2) | FAIL | FAIL | outline differs (area 0.024 %; Hausdorff 0.016620543157358728 mm) |
| k10-text-vars | copper top | solids | 3.477 | 3.456 | 1.411 | 0.602 | 0.018876 | 0.009870 | 1.5100..1.5450 | 1.5100..1.5450 | -0.62 | 26 / 71 (0) | FAIL | FAIL | outline differs (area 0.602 %; Hausdorff 0.018875657660800016 mm); thickness/volume differs (ref 0.1217 vs module 0.1209 mm3) |
| k10-text-vars | mask bottom | flat faces | 8000.000 | 8000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-text-vars | mask top | flat faces | 8000.000 | 8000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-text-vars | silkscreen bottom | flat faces | 37.782 | 37.688 | 1.514 | 0.249 | 0.025272 | 0.013025 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 301 / 566 (0) | FAIL | FAIL | outline differs (area 0.249 %; Hausdorff 0.025272233918116168 mm) |
| k10-text-vars | silkscreen top | flat faces | 156.117 | 155.354 | 1.494 | 0.488 | 0.034268 | 0.011697 | 1.5850..1.5850 | 1.5850..1.5850 | - | 1110 / 2514 (0) | FAIL | FAIL | outline differs (area 0.488 %; Hausdorff 0.034268371935182645 mm) |
| k10-via-default-open | copper bottom | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| k10-via-default-open | copper inner 1 | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.9950..1.0300 | 0.9950..1.0300 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| k10-via-default-open | copper inner 2 | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.4800..0.5150 | 0.4800..0.5150 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| k10-via-default-open | copper top | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5450 | 1.5100..1.5450 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| k10-via-default-open | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| k10-via-default-open | mask top | flat faces | 1499.498 | 1499.498 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 1 / 1 (1) | PASS | PASS |  |
| k10-via-tenting-spans | copper bottom | solids | 1.960 | 1.960 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 10 / 10 (10) | PASS | PASS |  |
| k10-via-tenting-spans | copper inner 1 | solids | 2.744 | 2.744 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.9950..1.0300 | 0.9950..1.0300 | -0.11 | 14 / 14 (14) | PASS | PASS |  |
| k10-via-tenting-spans | copper inner 2 | solids | 2.352 | 2.352 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.4800..0.5150 | 0.4800..0.5150 | -0.11 | 12 / 12 (12) | PASS | PASS |  |
| k10-via-tenting-spans | copper top | solids | 2.352 | 2.352 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5450 | 1.5100..1.5450 | -0.11 | 12 / 12 (12) | PASS | PASS |  |
| k10-via-tenting-spans | mask bottom | flat faces | 1498.996 | 1498.996 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 2 / 2 (2) | PASS | PASS |  |
| k10-via-tenting-spans | mask top | flat faces | 1498.996 | 1498.996 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 2 / 2 (2) | PASS | PASS |  |
| k10-zone-cutout | copper top | solids | 761.405 | 761.458 | 0.007 | 0.007 | 0.005007 | 0.003944 | 1.5100..1.5450 | 1.5100..1.5450 | 0.01 | 5 / 5 (2) | PASS | PASS |  |
| k10-zone-cutout | mask bottom | flat faces | 1471.685 | 1471.732 | 0.003 | 0.003 | 0.003016 | 0.002799 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 1 / 1 (1) | PASS | PASS |  |
| k10-zone-cutout | mask top | flat faces | 1471.685 | 1471.732 | 0.003 | 0.003 | 0.003016 | 0.002799 | 1.5600..1.5600 | 1.5600..1.5600 | - | 1 / 1 (1) | PASS | PASS |  |
| k10-zone-thermal | copper bottom | solids | 1.960 | 1.960 | 0.023 | 0.000 | 0.000373 | 0.000355 | -0.0400..0.0000 | -0.0400..0.0000 | -0.07 | 4 / 6 (6) | FAIL | PASS |  |
| k10-zone-thermal | copper top | solids | 795.057 | 795.082 | 0.004 | 0.003 | 0.005007 | 0.003836 | 1.5100..1.5500 | 1.5100..1.5500 | -0.10 | 17 / 18 (7) | FAIL | PASS |  |
| k10-zone-thermal | mask bottom | flat faces | 1497.991 | 1497.991 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 1 / 1 (1) | PASS | PASS |  |
| k10-zone-thermal | mask top | flat faces | 1497.991 | 1497.991 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5600..1.5600 | 1.5600..1.5600 | - | 1 / 1 (1) | PASS | PASS |  |
| k10-zone-thermal | silkscreen top | flat faces | 0.637 | 0.630 | 2.130 | 1.082 | 0.013281 | 0.012275 | 1.5850..1.5850 | 1.5850..1.5850 | - | 8 / 15 (0) | FAIL | FAIL | outline differs (area 1.082 %; Hausdorff 0.01328141266653935 mm) |
| model-placements | copper bottom | solids | 4.400 | 4.400 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | 0.00 | 0 / 0 (0) | PASS | PASS |  |
| model-placements | copper top | solids | 4.400 | 4.400 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 0 / 0 (0) | PASS | PASS |  |
| model-placements | mask bottom | flat faces | 1495.600 | 1495.600 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| model-placements | mask top | flat faces | 1495.600 | 1495.600 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| model-placements | silkscreen bottom | flat faces | 1.768 | 1.766 | 1.442 | 0.125 | 0.021756 | 0.017211 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 19 / 31 (0) | FAIL | FAIL | outline differs (area 0.125 %; Hausdorff 0.021755634161436742 mm) |
| model-placements | silkscreen top | flat faces | 1.805 | 1.809 | 1.811 | 0.195 | 0.028126 | 0.019967 | 1.5850..1.5850 | 1.5850..1.5850 | - | 24 / 36 (0) | FAIL | FAIL | outline differs (area 0.195 %; Hausdorff 0.028125537355210485 mm) |
| one-bottom-resistor | copper bottom | solids | 1.710 | 1.710 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | 0.00 | 0 / 0 (0) | PASS | PASS |  |
| one-bottom-resistor | mask bottom | flat faces | 1498.290 | 1498.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| one-bottom-resistor | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| one-bottom-resistor | silkscreen bottom | flat faces | 0.950 | 0.946 | 0.898 | 0.400 | 0.007130 | 0.006337 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 16 (0) | FAIL | PASS |  |
| one-resistor | copper top | solids | 1.710 | 1.710 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 0 / 0 (0) | PASS | PASS |  |
| one-resistor | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| one-resistor | mask top | flat faces | 1498.290 | 1498.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| one-resistor | silkscreen top | flat faces | 0.950 | 0.946 | 0.971 | 0.461 | 0.012820 | 0.007579 | 1.5850..1.5850 | 1.5850..1.5850 | - | 10 / 14 (0) | FAIL | FAIL | outline differs (area 0.461 %; Hausdorff 0.012819674077361103 mm) |
| one-thru-hole-pads | copper bottom | solids | 3.772 | 3.772 | 0.026 | 0.000 | 0.000373 | 0.000359 | -0.0400..0.0000 | -0.0400..0.0000 | -0.04 | 5 / 10 (6) | FAIL | PASS |  |
| one-thru-hole-pads | copper top | solids | 3.772 | 3.772 | 0.026 | 0.000 | 0.000373 | 0.000359 | 1.5100..1.5500 | 1.5100..1.5500 | -0.04 | 5 / 10 (6) | FAIL | PASS |  |
| one-thru-hole-pads | mask bottom | flat faces | 1491.940 | 1491.940 | 0.000 | 0.000 | 0.000002 | 0.000001 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 4 / 4 (2) | PASS | PASS |  |
| one-thru-hole-pads | mask top | flat faces | 1491.940 | 1491.940 | 0.000 | 0.000 | 0.000002 | 0.000001 | 1.5600..1.5600 | 1.5600..1.5600 | - | 4 / 4 (2) | PASS | PASS |  |
| one-thru-hole-pads | silkscreen top | flat faces | 0.604 | 0.602 | 1.692 | 0.450 | 0.012391 | 0.011441 | 1.5850..1.5850 | 1.5850..1.5850 | - | 8 / 11 (0) | FAIL | FAIL | outline differs (area 0.450 %; Hausdorff 0.012390754125171757 mm) |
| one-track-arc-via | copper bottom | solids | 8.517 | 8.517 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0350..0.0000 | -0.0350..0.0000 | -0.01 | 4 / 4 (2) | PASS | PASS |  |
| one-track-arc-via | copper top | solids | 7.980 | 8.014 | 0.431 | 0.431 | 0.005116 | 0.005058 | 1.5100..1.5450 | 1.5100..1.5450 | 0.41 | 8 / 8 (2) | PASS | PASS |  |
| one-track-arc-via | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| one-track-arc-via | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| one-zone | copper bottom | solids | 0.392 | 0.392 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 2 / 2 (2) | PASS | PASS |  |
| one-zone | copper top | solids | 797.808 | 797.821 | 0.002 | 0.002 | 0.005007 | 0.003845 | 1.5100..1.5450 | 1.5100..1.5450 | 0.00 | 7 / 7 (4) | PASS | PASS |  |
| one-zone | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| one-zone | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| outline-shapes | mask bottom | flat faces | 1436.490 | 1436.499 | 0.003 | 0.001 | 0.003076 | 0.002864 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 2 / 2 (1) | PASS | PASS |  |
| outline-shapes | mask top | flat faces | 1436.490 | 1436.499 | 0.003 | 0.001 | 0.003076 | 0.002864 | 1.5600..1.5600 | 1.5600..1.5600 | - | 2 / 2 (1) | PASS | PASS |  |
| pad-arcs | copper bottom | solids | 15.725 | 15.800 | 0.559 | 0.479 | 0.005578 | 0.005377 | -0.0400..0.0000 | -0.0400..0.0000 | 0.44 | 15 / 30 (6) | FAIL | PASS |  |
| pad-arcs | copper top | solids | 21.231 | 24.241 | 14.455 | 14.180 | 1.100482 | 1.099978 | 1.5100..1.5500 | 1.5100..1.5500 | 18.08 | 20 / 40 (12) | FAIL | FAIL | outline differs (area 14.180 %; Hausdorff 1.1004815197051738 mm); thickness/volume differs (ref 0.8212 vs module 0.9696 mm3) |
| pad-arcs | mask bottom | flat faces | 1484.666 | 1484.679 | 0.017 | 0.001 | 0.010137 | 0.009286 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 16 / 16 (3) | PASS | FAIL | outline differs (area 0.001 %; Hausdorff 0.010136595996570776 mm) |
| pad-arcs | mask top | flat faces | 1475.867 | 1475.886 | 0.025 | 0.001 | 0.010137 | 0.009598 | 1.5600..1.5600 | 1.5600..1.5600 | - | 23 / 24 (5) | FAIL | FAIL | outline differs (area 0.001 %; Hausdorff 0.01013659599656828 mm) |
| pad-arcs | silkscreen bottom | flat faces | 1.814 | 1.808 | 1.293 | 0.299 | 0.018648 | 0.006958 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 24 / 36 (0) | FAIL | FAIL | outline differs (area 0.299 %; Hausdorff 0.018648472597625775 mm) |
| pad-arcs | silkscreen top | flat faces | 1.770 | 1.766 | 1.204 | 0.196 | 0.007134 | 0.006490 | 1.5850..1.5850 | 1.5850..1.5850 | - | 21 / 34 (0) | FAIL | PASS |  |
| pad-shapes | copper bottom | solids | 3.945 | 3.946 | 0.041 | 0.009 | 0.003850 | 0.001178 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 4 (2) | FAIL | PASS |  |
| pad-shapes | copper top | solids | 42.906 | 42.907 | 0.004 | 0.001 | 0.003850 | 0.000381 | 1.5100..1.5500 | 1.5100..1.5500 | -0.01 | 12 / 24 (2) | FAIL | PASS |  |
| pad-shapes | mask bottom | flat faces | 1495.614 | 1495.622 | 0.001 | 0.001 | 0.003853 | 0.002705 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 1 / 1 (0) | PASS | PASS |  |
| pad-shapes | mask top | flat faces | 1456.653 | 1456.663 | 0.001 | 0.001 | 0.003853 | 0.002107 | 1.5600..1.5600 | 1.5600..1.5600 | - | 11 / 11 (0) | PASS | PASS |  |
| pad-shapes | silkscreen top | flat faces | 0.846 | 0.844 | 1.091 | 0.243 | 0.007134 | 0.006432 | 1.5850..1.5850 | 1.5850..1.5850 | - | 10 / 15 (0) | FAIL | PASS |  |
| pad-shapes-turned | copper bottom | solids | 25.142 | 25.142 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 4 (0) | FAIL | PASS |  |
| pad-shapes-turned | copper top | solids | 34.534 | 34.534 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 4 / 8 (0) | FAIL | PASS |  |
| pad-shapes-turned | mask bottom | flat faces | 1474.858 | 1474.860 | 0.000 | 0.000 | 0.002378 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 2 / 2 (0) | PASS | PASS |  |
| pad-shapes-turned | mask top | flat faces | 1465.467 | 1465.470 | 0.000 | 0.000 | 0.004771 | 0.000669 | 1.5600..1.5600 | 1.5600..1.5600 | - | 4 / 4 (0) | PASS | PASS |  |
| pad-shapes-turned | silkscreen bottom | flat faces | 1.814 | 1.808 | 1.293 | 0.299 | 0.018648 | 0.006958 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 24 / 36 (0) | FAIL | FAIL | outline differs (area 0.299 %; Hausdorff 0.018648472597625775 mm) |
| pad-shapes-turned | silkscreen top | flat faces | 1.770 | 1.766 | 1.204 | 0.196 | 0.007134 | 0.006490 | 1.5850..1.5850 | 1.5850..1.5850 | - | 21 / 34 (0) | FAIL | PASS |  |
| rims-via-no | copper bottom | solids | 0.392 | 0.392 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 2 / 2 (2) | PASS | PASS |  |
| rims-via-no | copper top | solids | 0.392 | 0.392 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5450 | 1.5100..1.5450 | -0.11 | 2 / 2 (2) | PASS | PASS |  |
| rims-via-no | mask bottom | flat faces | 399.498 | 399.498 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 1 / 1 (1) | PASS | PASS |  |
| rims-via-no | mask top | flat faces | 399.498 | 399.498 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 1 / 1 (1) | PASS | PASS |  |
| rims-via-yes | copper bottom | solids | 0.392 | 0.392 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 2 / 2 (2) | PASS | PASS |  |
| rims-via-yes | copper top | solids | 0.392 | 0.392 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5450 | 1.5100..1.5450 | -0.11 | 2 / 2 (2) | PASS | PASS |  |
| rims-via-yes | mask bottom | flat faces | 400.000 | 400.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| rims-via-yes | mask top | flat faces | 400.000 | 400.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| rims-zone-large | copper top | solids | 255.516 | 255.497 | 0.007 | 0.007 | 0.006363 | 0.005939 | 1.5100..1.5450 | 1.5100..1.5450 | -0.01 | 4 / 4 (0) | PASS | PASS |  |
| rims-zone-large | mask bottom | flat faces | 400.000 | 400.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| rims-zone-large | mask top | flat faces | 400.000 | 400.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| rims-zone-small | copper top | solids | 255.784 | 255.776 | 0.003 | 0.003 | 0.003804 | 0.003801 | 1.5100..1.5450 | 1.5100..1.5450 | -0.00 | 4 / 4 (0) | PASS | PASS |  |
| rims-zone-small | mask bottom | flat faces | 400.000 | 400.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| rims-zone-small | mask top | flat faces | 400.000 | 400.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| silkscreen | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| silkscreen | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| silkscreen | silkscreen top | flat faces | 10.611 | 10.613 | 0.633 | 0.024 | 0.016621 | 0.003131 | 1.5850..1.5850 | 1.5850..1.5850 | - | 30 / 40 (2) | FAIL | FAIL | outline differs (area 0.024 %; Hausdorff 0.016620543157358728 mm) |
| stk-4layer | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer | copper inner 1 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.2675..1.3025 | 1.2675..1.3025 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer | copper inner 2 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.2500..0.2675 | 0.2500..0.2675 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.4525..1.4925 | 1.4525..1.4925 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-4layer | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5025..1.5025 | 1.5025..1.5025 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-4layer | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-4layer | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.5275..1.5275 | 1.5275..1.5275 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-4layer-nostack | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer-nostack | copper inner 1 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.9950..1.0300 | 0.9950..1.0300 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer-nostack | copper inner 2 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.4800..0.5150 | 0.4800..0.5150 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer-nostack | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-4layer-nostack | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-4layer-nostack | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-4layer-nostack | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-4layer-nostack | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.5850..1.5850 | 1.5850..1.5850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-6layer | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-6layer | copper inner 1 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.1575..1.1750 | 1.1575..1.1750 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-6layer | copper inner 2 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.8225..0.8575 | 0.8225..0.8575 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-6layer | copper inner 3 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.6375..0.6725 | 0.6375..0.6725 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-6layer | copper inner 4 | solids | 45.196 | 45.196 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.1200..0.1375 | 0.1200..0.1375 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-6layer | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.2750..1.3150 | 1.2750..1.3150 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-6layer | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-6layer | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.3250..1.3250 | 1.3250..1.3250 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-6layer | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-6layer | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.3500..1.3500 | 1.3500..1.3500 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-asym-cu | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-asym-cu | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5000..1.5750 | 1.5000..1.5750 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-asym-cu | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-asym-cu | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5850..1.5850 | 1.5850..1.5850 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-asym-cu | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-asym-cu | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.6100..1.6100 | 1.6100..1.6100 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-mismatch-sum1.2-gen1.6 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-mismatch-sum1.2-gen1.6 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.1100..1.1500 | 1.1100..1.1500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-mismatch-sum1.2-gen1.6 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-mismatch-sum1.2-gen1.6 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.1600..1.1600 | 1.1600..1.1600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-mismatch-sum1.2-gen1.6 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-mismatch-sum1.2-gen1.6 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.1850..1.1850 | 1.1850..1.1850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-mismatch-sum1.6-gen2.0 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-mismatch-sum1.6-gen2.0 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-mismatch-sum1.6-gen2.0 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-mismatch-sum1.6-gen2.0 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-mismatch-sum1.6-gen2.0 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-mismatch-sum1.6-gen2.0 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.5850..1.5850 | 1.5850..1.5850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T0.4 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T0.4 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.3100..0.3500 | 0.3100..0.3500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T0.4 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T0.4 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 0.3600..0.3600 | 0.3600..0.3600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T0.4 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T0.4 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 0.3850..0.3850 | 0.3850..0.3850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T0.6 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T0.6 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.5100..0.5500 | 0.5100..0.5500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T0.6 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T0.6 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 0.5600..0.5600 | 0.5600..0.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T0.6 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T0.6 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 0.5850..0.5850 | 0.5850..0.5850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T0.8 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T0.8 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.7100..0.7500 | 0.7100..0.7500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T0.8 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T0.8 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 0.7600..0.7600 | 0.7600..0.7600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T0.8 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T0.8 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 0.7850..0.7850 | 0.7850..0.7850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T1.0 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T1.0 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 0.9100..0.9500 | 0.9100..0.9500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T1.0 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T1.0 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 0.9600..0.9600 | 0.9600..0.9600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T1.0 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T1.0 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 0.9850..0.9850 | 0.9850..0.9850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T1.2 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T1.2 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.1100..1.1500 | 1.1100..1.1500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T1.2 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T1.2 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.1600..1.1600 | 1.1600..1.1600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T1.2 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T1.2 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.1850..1.1850 | 1.1850..1.1850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T1.6 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T1.6 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5100..1.5500 | 1.5100..1.5500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T1.6 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T1.6 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T1.6 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T1.6 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.5850..1.5850 | 1.5850..1.5850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T2.0 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T2.0 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.9100..1.9500 | 1.9100..1.9500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T2.0 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T2.0 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.9600..1.9600 | 1.9600..1.9600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T2.0 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T2.0 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 1.9850..1.9850 | 1.9850..1.9850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T2.4 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T2.4 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 2.3100..2.3500 | 2.3100..2.3500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T2.4 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T2.4 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 2.3600..2.3600 | 2.3600..2.3600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T2.4 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T2.4 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 2.3850..2.3850 | 2.3850..2.3850 | - | 9 / 16 (0) | FAIL | PASS |  |
| stk-nostack-T3.2 | copper bottom | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | -0.0400..0.0000 | -0.0400..0.0000 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T3.2 | copper top | solids | 46.906 | 46.906 | 0.000 | 0.000 | 0.000001 | 0.000000 | 3.1100..3.1500 | 3.1100..3.1500 | -0.00 | 2 / 2 (0) | PASS | PASS |  |
| stk-nostack-T3.2 | mask bottom | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T3.2 | mask top | flat faces | 2398.290 | 2398.290 | 0.000 | 0.000 | 0.000000 | 0.000000 | 3.1600..3.1600 | 3.1600..3.1600 | - | 0 / 0 (0) | PASS | PASS |  |
| stk-nostack-T3.2 | silkscreen bottom | flat faces | 0.672 | 0.678 | 1.376 | 0.894 | 0.017143 | 0.012750 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 11 / 19 (0) | FAIL | FAIL | outline differs (area 0.894 %; Hausdorff 0.017142996262279553 mm) |
| stk-nostack-T3.2 | silkscreen top | flat faces | 0.624 | 0.625 | 0.603 | 0.252 | 0.007717 | 0.004317 | 3.1850..3.1850 | 3.1850..3.1850 | - | 9 / 16 (0) | FAIL | PASS |  |
| text-justify | mask bottom | flat faces | 41472.000 | 41472.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| text-justify | mask top | flat faces | 41472.000 | 41472.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| text-justify | silkscreen bottom | flat faces | 78.821 | 78.412 | 1.010 | 0.518 | 0.005837 | 0.004640 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 250 / 350 (0) | FAIL | FAIL | outline differs (area 0.518 %; Hausdorff 0.005836679278536321 mm) |
| text-justify | silkscreen top | flat faces | 224.243 | 223.450 | 1.031 | 0.354 | 0.016424 | 0.007051 | 1.5850..1.5850 | 1.5850..1.5850 | - | 620 / 812 (0) | FAIL | FAIL | outline differs (area 0.354 %; Hausdorff 0.01642399999997224 mm) |
| text-knockout | mask bottom | flat faces | 90000.000 | 90000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| text-knockout | mask top | flat faces | 90000.000 | 90000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| text-knockout | silkscreen bottom | flat faces | 27.232 | 27.278 | 0.391 | 0.171 | 0.010814 | 0.006544 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 48 / 55 (0) | FAIL | FAIL | outline differs (area 0.171 %; Hausdorff 0.010814288595638573 mm) |
| text-knockout | silkscreen top | flat faces | 451.808 | 453.058 | 0.559 | 0.277 | 0.019795 | 0.004024 | 1.5850..1.5850 | 1.5850..1.5850 | - | 745 / 1119 (0) | FAIL | FAIL | outline differs (area 0.277 %; Hausdorff 0.019794634056097257 mm) |
| text-plain | mask bottom | flat faces | 90000.000 | 90000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| text-plain | mask top | flat faces | 90000.000 | 90000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| text-plain | silkscreen bottom | flat faces | 5.931 | 5.915 | 0.818 | 0.264 | 0.019661 | 0.008313 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 47 / 55 (0) | FAIL | FAIL | outline differs (area 0.264 %; Hausdorff 0.019660972807251542 mm) |
| text-plain | silkscreen top | flat faces | 143.501 | 142.883 | 0.840 | 0.431 | 0.013888 | 0.004477 | 1.5850..1.5850 | 1.5850..1.5850 | - | 748 / 1122 (0) | FAIL | FAIL | outline differs (area 0.431 %; Hausdorff 0.013888181547451722 mm) |
| text-strings | mask bottom | flat faces | 13824.000 | 13824.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| text-strings | mask top | flat faces | 13824.000 | 13824.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| text-strings | silkscreen top | flat faces | 61.237 | 60.974 | 1.667 | 0.429 | 0.054544 | 0.017219 | 1.5850..1.5850 | 1.5850..1.5850 | - | 326 / 708 (0) | FAIL | FAIL | outline differs (area 0.429 %; Hausdorff 0.05454433445501649 mm) |
| text-sweep-knockout | mask bottom | flat faces | 99000.000 | 99000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| text-sweep-knockout | mask top | flat faces | 99000.000 | 99000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| text-sweep-knockout | silkscreen top | flat faces | 470.946 | 472.136 | 0.482 | 0.253 | 0.071643 | 0.004961 | 1.5850..1.5850 | 1.5850..1.5850 | - | 637 / 1059 (0) | FAIL | FAIL | outline differs (area 0.253 %; Hausdorff 0.07164254445692107 mm) |
| text-sweep-plain | mask bottom | flat faces | 99000.000 | 99000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| text-sweep-plain | mask top | flat faces | 99000.000 | 99000.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| text-sweep-plain | silkscreen top | flat faces | 152.663 | 152.297 | 0.733 | 0.240 | 0.071642 | 0.008055 | 1.5850..1.5850 | 1.5850..1.5850 | - | 646 / 1127 (0) | FAIL | FAIL | outline differs (area 0.240 %; Hausdorff 0.07164204736284319 mm) |
| user-like | copper bottom | solids | 20.738 | 20.738 | 0.014 | 0.000 | 0.000373 | 0.000353 | -0.0400..0.0000 | -0.0400..0.0000 | -0.02 | 36 / 72 (20) | FAIL | PASS |  |
| user-like | copper top | solids | 25.406 | 25.406 | 0.012 | 0.000 | 0.000373 | 0.000348 | 1.5100..1.5500 | 1.5100..1.5500 | -0.02 | 56 / 112 (20) | FAIL | PASS |  |
| user-like | mask bottom | flat faces | 1974.110 | 1974.110 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 28 / 28 (2) | PASS | PASS |  |
| user-like | mask top | flat faces | 1969.442 | 1969.441 | 0.000 | 0.000 | 0.002767 | 0.000001 | 1.5600..1.5600 | 1.5600..1.5600 | - | 48 / 48 (2) | PASS | PASS |  |
| user-like | silkscreen bottom | flat faces | 0.947 | 0.944 | 1.327 | 0.301 | 0.019112 | 0.016054 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 15 / 13 (0) | FAIL | FAIL | outline differs (area 0.301 %; Hausdorff 0.019112426243021678 mm) |
| user-like | silkscreen top | flat faces | 44.299 | 44.301 | 0.172 | 0.005 | 0.019219 | 0.004382 | 1.5850..1.5850 | 1.5850..1.5850 | - | 106 / 244 (1) | FAIL | FAIL | outline differs (area 0.005 %; Hausdorff 0.019218582106777227 mm) |
| user-like-edge | copper bottom | solids | 20.738 | 20.738 | 0.014 | 0.000 | 0.000373 | 0.000353 | -0.0400..0.0000 | -0.0400..0.0000 | -0.02 | 36 / 72 (20) | FAIL | PASS |  |
| user-like-edge | copper top | solids | 25.406 | 25.406 | 0.012 | 0.000 | 0.000373 | 0.000348 | 1.5100..1.5500 | 1.5100..1.5500 | -0.02 | 56 / 112 (20) | FAIL | PASS |  |
| user-like-edge | mask bottom | flat faces | 1974.110 | 1974.110 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 28 / 28 (2) | PASS | PASS |  |
| user-like-edge | mask top | flat faces | 1969.442 | 1969.441 | 0.000 | 0.000 | 0.002767 | 0.000001 | 1.5600..1.5600 | 1.5600..1.5600 | - | 48 / 48 (2) | PASS | PASS |  |
| user-like-edge | silkscreen bottom | flat faces | 0.947 | 0.944 | 1.327 | 0.301 | 0.019112 | 0.016054 | -0.0750..-0.0750 | -0.0750..-0.0750 | - | 15 / 13 (0) | FAIL | FAIL | outline differs (area 0.301 %; Hausdorff 0.019112426243021678 mm) |
| user-like-edge | silkscreen top | flat faces | 44.299 | 44.301 | 0.172 | 0.005 | 0.019219 | 0.004382 | 1.5850..1.5850 | 1.5850..1.5850 | - | 106 / 244 (1) | FAIL | FAIL | outline differs (area 0.005 %; Hausdorff 0.019218582106777227 mm) |
| via-default-open | copper bottom | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| via-default-open | copper inner 1 | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.9950..1.0300 | 0.9950..1.0300 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| via-default-open | copper inner 2 | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.4800..0.5150 | 0.4800..0.5150 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| via-default-open | copper top | solids | 0.784 | 0.784 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5450 | 1.5100..1.5450 | -0.11 | 4 / 4 (4) | PASS | PASS |  |
| via-default-open | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| via-default-open | mask top | flat faces | 1499.498 | 1499.498 | 0.000 | 0.000 | 0.000001 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 1 / 1 (1) | PASS | PASS |  |
| via-tenting-spans | copper bottom | solids | 1.960 | 1.960 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0350..0.0000 | -0.0350..0.0000 | -0.11 | 10 / 10 (10) | PASS | PASS |  |
| via-tenting-spans | copper inner 1 | solids | 2.744 | 2.744 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.9950..1.0300 | 0.9950..1.0300 | -0.11 | 14 / 14 (14) | PASS | PASS |  |
| via-tenting-spans | copper inner 2 | solids | 2.352 | 2.352 | 0.000 | 0.000 | 0.000001 | 0.000001 | 0.4800..0.5150 | 0.4800..0.5150 | -0.11 | 12 / 12 (12) | PASS | PASS |  |
| via-tenting-spans | copper top | solids | 2.352 | 2.352 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5100..1.5450 | 1.5100..1.5450 | -0.11 | 12 / 12 (12) | PASS | PASS |  |
| via-tenting-spans | mask bottom | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 0 / 0 (0) | PASS | PASS |  |
| via-tenting-spans | mask top | flat faces | 1500.000 | 1500.000 | 0.000 | 0.000 | 0.000000 | 0.000000 | 1.5600..1.5600 | 1.5600..1.5600 | - | 0 / 0 (0) | PASS | PASS |  |
| zone-thermal | copper bottom | solids | 1.960 | 1.960 | 0.023 | 0.000 | 0.000373 | 0.000355 | -0.0400..0.0000 | -0.0400..0.0000 | -0.07 | 4 / 6 (6) | FAIL | PASS |  |
| zone-thermal | copper top | solids | 795.057 | 795.082 | 0.004 | 0.003 | 0.005007 | 0.003836 | 1.5100..1.5500 | 1.5100..1.5500 | -0.10 | 17 / 18 (7) | FAIL | PASS |  |
| zone-thermal | mask bottom | flat faces | 1497.991 | 1497.991 | 0.000 | 0.000 | 0.000001 | 0.000001 | -0.0500..-0.0500 | -0.0500..-0.0500 | - | 1 / 1 (1) | PASS | PASS |  |
| zone-thermal | mask top | flat faces | 1497.991 | 1497.991 | 0.000 | 0.000 | 0.000001 | 0.000001 | 1.5600..1.5600 | 1.5600..1.5600 | - | 1 / 1 (1) | PASS | PASS |  |
| zone-thermal | silkscreen top | flat faces | 0.604 | 0.602 | 1.692 | 0.450 | 0.012391 | 0.011441 | 1.5850..1.5850 | 1.5850..1.5850 | - | 8 / 11 (0) | FAIL | FAIL | outline differs (area 0.450 %; Hausdorff 0.012390754125171757 mm) |

## Silkscreen area per text (text test boards; plain and knockout)
Text rows: 361 PASS, 51 FAIL (unchanged text criterion: mean offset < 0.002 mm and maximum offset < 0.01 mm).

Each row clips both silkscreens to the text's cell. Module = overlays, KiCad = silkscreen faces (knockout: the filled box with the glyph holes).

| board | text id | text | s | th | justify | rot | layer | style | KiCad area mm2 | module area mm2 | sym diff % of KiCad | result |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| text-knockout | 0 | `H` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.8960 | 0.8994 | 0.9 | PASS |
| text-knockout | 1 | `H` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.8960 | 0.8998 | 0.9 | PASS |
| text-knockout | 2 | `H` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.8960 | 0.8994 | 0.7 | PASS |
| text-knockout | 3 | `H` | 1 | 0.15 | center | 30 | F.SilkS | - | 0.8960 | 0.8998 | 0.7 | PASS |
| text-knockout | 4 | `H` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.9308 | 0.9376 | 1.6 | PASS |
| text-knockout | 5 | `H` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.9307 | 0.9376 | 1.6 | PASS |
| text-knockout | 6 | `H` | 1 | 0.3 | center | 0 | F.SilkS | - | 0.9308 | 0.9376 | 1.0 | PASS |
| text-knockout | 7 | `H` | 1 | 0.3 | center | 30 | F.SilkS | - | 0.9307 | 0.9376 | 1.0 | PASS |
| text-knockout | 8 | `H` | 2 | 0.15 | left | 0 | F.SilkS | - | 3.7226 | 3.7296 | 0.5 | PASS |
| text-knockout | 9 | `H` | 2 | 0.15 | left | 30 | F.SilkS | - | 3.7226 | 3.7297 | 0.5 | PASS |
| text-knockout | 10 | `H` | 2 | 0.15 | center | 0 | F.SilkS | - | 3.7226 | 3.7296 | 0.3 | PASS |
| text-knockout | 11 | `H` | 2 | 0.15 | center | 30 | F.SilkS | - | 3.7226 | 3.7302 | 0.3 | PASS |
| text-knockout | 12 | `H` | 2 | 0.3 | left | 0 | F.SilkS | - | 3.5919 | 3.6092 | 0.9 | PASS |
| text-knockout | 13 | `H` | 2 | 0.3 | left | 30 | F.SilkS | - | 3.5917 | 3.6092 | 0.9 | PASS |
| text-knockout | 14 | `H` | 2 | 0.3 | center | 0 | F.SilkS | - | 3.5919 | 3.6092 | 0.6 | PASS |
| text-knockout | 15 | `H` | 2 | 0.3 | center | 30 | F.SilkS | - | 3.5917 | 3.6092 | 0.6 | PASS |
| text-knockout | 16 | `HH` | 1 | 0.15 | left | 0 | F.SilkS | - | 1.9344 | 1.9416 | 0.8 | PASS |
| text-knockout | 17 | `HH` | 1 | 0.15 | left | 30 | F.SilkS | - | 1.9343 | 1.9416 | 0.8 | PASS |
| text-knockout | 18 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | - | 1.9344 | 1.9416 | 0.7 | PASS |
| text-knockout | 19 | `HH` | 1 | 0.15 | center | 30 | F.SilkS | - | 1.9343 | 1.9416 | 0.6 | PASS |
| text-knockout | 20 | `HH` | 1 | 0.3 | left | 0 | F.SilkS | - | 1.8260 | 1.8404 | 1.4 | PASS |
| text-knockout | 21 | `HH` | 1 | 0.3 | left | 30 | F.SilkS | - | 1.8258 | 1.8404 | 1.4 | PASS |
| text-knockout | 22 | `HH` | 1 | 0.3 | center | 0 | F.SilkS | - | 1.8260 | 1.8404 | 1.0 | PASS |
| text-knockout | 23 | `HH` | 1 | 0.3 | center | 30 | F.SilkS | - | 1.8258 | 1.8404 | 1.0 | PASS |
| text-knockout | 24 | `HH` | 2 | 0.15 | left | 0 | F.SilkS | - | 8.3728 | 8.3878 | 0.4 | PASS |
| text-knockout | 25 | `HH` | 2 | 0.15 | left | 30 | F.SilkS | - | 8.3727 | 8.3878 | 0.4 | PASS |
| text-knockout | 26 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | - | 8.3728 | 8.3878 | 0.3 | PASS |
| text-knockout | 27 | `HH` | 2 | 0.15 | center | 30 | F.SilkS | - | 8.3727 | 8.3878 | 0.3 | PASS |
| text-knockout | 28 | `HH` | 2 | 0.3 | left | 0 | F.SilkS | - | 7.7533 | 7.7907 | 0.8 | PASS |
| text-knockout | 29 | `HH` | 2 | 0.3 | left | 30 | F.SilkS | - | 7.7529 | 7.7907 | 0.8 | PASS |
| text-knockout | 30 | `HH` | 2 | 0.3 | center | 0 | F.SilkS | - | 7.7533 | 7.7907 | 0.6 | PASS |
| text-knockout | 31 | `HH` | 2 | 0.3 | center | 30 | F.SilkS | - | 7.7529 | 7.7907 | 0.6 | PASS |
| text-knockout | 32 | `HHHH` | 1 | 0.15 | left | 0 | F.SilkS | - | 4.0111 | 4.0258 | 0.7 | PASS |
| text-knockout | 33 | `HHHH` | 1 | 0.15 | left | 30 | F.SilkS | - | 4.0110 | 4.0271 | 0.8 | PASS |
| text-knockout | 34 | `HHHH` | 1 | 0.15 | center | 0 | F.SilkS | - | 4.0111 | 4.0258 | 0.6 | PASS |
| text-knockout | 35 | `HHHH` | 1 | 0.15 | center | 30 | F.SilkS | - | 4.0110 | 4.0258 | 0.6 | PASS |
| text-knockout | 36 | `HHHH` | 1 | 0.3 | left | 0 | F.SilkS | - | 3.6165 | 3.6458 | 1.4 | PASS |
| text-knockout | 37 | `HHHH` | 1 | 0.3 | left | 30 | F.SilkS | - | 3.6160 | 3.6458 | 1.3 | PASS |
| text-knockout | 38 | `HHHH` | 1 | 0.3 | center | 0 | F.SilkS | - | 3.6165 | 3.6458 | 1.0 | PASS |
| text-knockout | 39 | `HHHH` | 1 | 0.3 | center | 30 | F.SilkS | - | 3.6160 | 3.6458 | 0.9 | PASS |
| text-knockout | 40 | `HHHH` | 2 | 0.15 | left | 0 | F.SilkS | - | 17.6732 | 17.7040 | 0.3 | PASS |
| text-knockout | 41 | `HHHH` | 2 | 0.15 | left | 30 | F.SilkS | - | 17.6731 | 17.7067 | 0.4 | PASS |
| text-knockout | 42 | `HHHH` | 2 | 0.15 | center | 0 | F.SilkS | - | 17.6732 | 17.7041 | 0.3 | PASS |
| text-knockout | 43 | `HHHH` | 2 | 0.15 | center | 30 | F.SilkS | - | 17.6731 | 17.7067 | 0.3 | PASS |
| text-knockout | 44 | `HHHH` | 2 | 0.3 | left | 0 | F.SilkS | - | 16.0760 | 16.1538 | 0.7 | PASS |
| text-knockout | 45 | `HHHH` | 2 | 0.3 | left | 30 | F.SilkS | - | 16.0754 | 16.1538 | 0.7 | PASS |
| text-knockout | 46 | `HHHH` | 2 | 0.3 | center | 0 | F.SilkS | - | 16.0760 | 16.1538 | 0.5 | PASS |
| text-knockout | 47 | `HHHH` | 2 | 0.3 | center | 30 | F.SilkS | - | 16.0753 | 16.1538 | 0.5 | PASS |
| text-knockout | 48 | `Hg` | 1 | 0.15 | left | 0 | F.SilkS | - | 2.3453 | 2.3503 | 0.7 | PASS |
| text-knockout | 49 | `Hg` | 1 | 0.15 | left | 30 | F.SilkS | - | 2.3454 | 2.3503 | 0.7 | PASS |
| text-knockout | 50 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | - | 2.3453 | 2.3503 | 0.6 | PASS |
| text-knockout | 51 | `Hg` | 1 | 0.15 | center | 30 | F.SilkS | - | 2.3454 | 2.3506 | 0.6 | PASS |
| text-knockout | 52 | `Hg` | 1 | 0.3 | left | 0 | F.SilkS | - | 2.2698 | 2.2845 | 1.1 | PASS |
| text-knockout | 53 | `Hg` | 1 | 0.3 | left | 30 | F.SilkS | - | 2.2697 | 2.2845 | 1.1 | PASS |
| text-knockout | 54 | `Hg` | 1 | 0.3 | center | 0 | F.SilkS | - | 2.2698 | 2.2845 | 0.8 | PASS |
| text-knockout | 55 | `Hg` | 1 | 0.3 | center | 30 | F.SilkS | - | 2.2697 | 2.2845 | 0.8 | PASS |
| text-knockout | 56 | `Hg` | 2 | 0.15 | left | 0 | F.SilkS | - | 9.9627 | 9.9696 | 0.4 | FAIL |
| text-knockout | 57 | `Hg` | 2 | 0.15 | left | 30 | F.SilkS | - | 9.9586 | 9.9696 | 0.5 | FAIL |
| text-knockout | 58 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | - | 9.9627 | 9.9696 | 0.4 | FAIL |
| text-knockout | 59 | `Hg` | 2 | 0.15 | center | 30 | F.SilkS | - | 9.9586 | 9.9696 | 0.4 | FAIL |
| text-knockout | 60 | `Hg` | 2 | 0.3 | left | 0 | F.SilkS | - | 9.3986 | 9.4261 | 0.6 | PASS |
| text-knockout | 61 | `Hg` | 2 | 0.3 | left | 30 | F.SilkS | - | 9.3985 | 9.4261 | 0.6 | PASS |
| text-knockout | 62 | `Hg` | 2 | 0.3 | center | 0 | F.SilkS | - | 9.3986 | 9.4261 | 0.4 | PASS |
| text-knockout | 63 | `Hg` | 2 | 0.3 | center | 30 | F.SilkS | - | 9.3985 | 9.4261 | 0.4 | PASS |
| text-knockout | 64 | `|` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.4395 | 0.4404 | 1.3 | PASS |
| text-knockout | 65 | `|` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.4395 | 0.4404 | 1.3 | PASS |
| text-knockout | 66 | `|` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.4395 | 0.4403 | 0.7 | PASS |
| text-knockout | 67 | `|` | 1 | 0.15 | center | 30 | F.SilkS | - | 0.4395 | 0.4404 | 0.7 | PASS |
| text-knockout | 68 | `|` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.5630 | 0.5557 | 2.7 | PASS |
| text-knockout | 69 | `|` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.5629 | 0.5557 | 2.6 | PASS |
| text-knockout | 70 | `|` | 1 | 0.3 | center | 0 | F.SilkS | - | 0.5630 | 0.5557 | 2.1 | PASS |
| text-knockout | 71 | `|` | 1 | 0.3 | center | 30 | F.SilkS | - | 0.5629 | 0.5557 | 2.0 | PASS |
| text-knockout | 72 | `|` | 2 | 0.15 | left | 0 | F.SilkS | - | 1.6081 | 1.6096 | 0.7 | PASS |
| text-knockout | 73 | `|` | 2 | 0.15 | left | 30 | F.SilkS | - | 1.6081 | 1.6097 | 0.7 | PASS |
| text-knockout | 74 | `|` | 2 | 0.15 | center | 0 | F.SilkS | - | 1.6081 | 1.6095 | 0.4 | PASS |
| text-knockout | 75 | `|` | 2 | 0.15 | center | 30 | F.SilkS | - | 1.6081 | 1.6095 | 0.4 | PASS |
| text-knockout | 76 | `|` | 2 | 0.3 | left | 0 | F.SilkS | - | 1.7662 | 1.7490 | 1.8 | FAIL |
| text-knockout | 77 | `|` | 2 | 0.3 | left | 30 | F.SilkS | - | 1.7660 | 1.7490 | 1.8 | FAIL |
| text-knockout | 78 | `|` | 2 | 0.3 | center | 0 | F.SilkS | - | 1.7662 | 1.7490 | 1.4 | PASS |
| text-knockout | 79 | `|` | 2 | 0.3 | center | 30 | F.SilkS | - | 1.7660 | 1.7490 | 1.4 | PASS |
| text-knockout | 80 | `H` | 1 | 0.15 | center | 0 | F.SilkS | bold | 0.8960 | 0.8995 | 0.7 | PASS |
| text-knockout | 81 | `H` | 2 | 0.15 | center | 0 | F.SilkS | bold | 3.7226 | 3.7296 | 0.3 | PASS |
| text-knockout | 82 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | bold | 1.9344 | 1.9416 | 0.7 | PASS |
| text-knockout | 83 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | bold | 8.3728 | 8.3878 | 0.3 | PASS |
| text-knockout | 84 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | bold | 2.3453 | 2.3503 | 0.6 | PASS |
| text-knockout | 85 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | bold | 9.9627 | 9.9696 | 0.4 | FAIL |
| text-knockout | 86 | `H` | 1 | 0.15 | center | 0 | F.SilkS | italic | 1.0671 | 1.0687 | 0.4 | PASS |
| text-knockout | 87 | `H` | 2 | 0.15 | center | 0 | F.SilkS | italic | 4.3700 | 4.3735 | 0.2 | PASS |
| text-knockout | 88 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | italic | 2.1060 | 2.1086 | 0.4 | PASS |
| text-knockout | 89 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | italic | 9.0209 | 9.0271 | 0.2 | PASS |
| text-knockout | 90 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | italic | 2.4876 | 2.4876 | 0.4 | PASS |
| text-knockout | 91 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | italic | 10.5046 | 10.5026 | 0.3 | FAIL |
| text-knockout | 92 | `H` | 1 | 0.15 | center | 0 | B.SilkS | back | 0.8960 | 0.8995 | 0.7 | PASS |
| text-knockout | 93 | `H` | 2 | 0.15 | center | 0 | B.SilkS | back | 3.7226 | 3.7296 | 0.3 | PASS |
| text-knockout | 94 | `HH` | 1 | 0.15 | center | 0 | B.SilkS | back | 1.9344 | 1.9416 | 0.7 | PASS |
| text-knockout | 95 | `HH` | 2 | 0.15 | center | 0 | B.SilkS | back | 8.3728 | 8.3877 | 0.3 | PASS |
| text-knockout | 96 | `Hg` | 1 | 0.15 | center | 0 | B.SilkS | back | 2.3464 | 2.3502 | 0.6 | PASS |
| text-knockout | 97 | `Hg` | 2 | 0.15 | center | 0 | B.SilkS | back | 9.9593 | 9.9697 | 0.4 | FAIL |
| text-plain | 0 | `H` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.3962 | 0.3952 | 0.8 | PASS |
| text-plain | 1 | `H` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.3962 | 0.3951 | 0.8 | PASS |
| text-plain | 2 | `H` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.3962 | 0.3952 | 0.4 | PASS |
| text-plain | 3 | `H` | 1 | 0.15 | center | 30 | F.SilkS | - | 0.3962 | 0.3951 | 0.4 | PASS |
| text-plain | 4 | `H` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.6712 | 0.6681 | 1.0 | PASS |
| text-plain | 5 | `H` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.6713 | 0.6681 | 1.0 | PASS |
| text-plain | 6 | `H` | 1 | 0.3 | center | 0 | F.SilkS | - | 0.6712 | 0.6681 | 0.6 | PASS |
| text-plain | 7 | `H` | 1 | 0.3 | center | 30 | F.SilkS | - | 0.6713 | 0.6681 | 0.6 | PASS |
| text-plain | 8 | `H` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.7797 | 0.7771 | 0.9 | PASS |
| text-plain | 9 | `H` | 2 | 0.15 | left | 30 | F.SilkS | - | 0.7798 | 0.7771 | 0.9 | PASS |
| text-plain | 10 | `H` | 2 | 0.15 | center | 0 | F.SilkS | - | 0.7797 | 0.7772 | 0.4 | PASS |
| text-plain | 11 | `H` | 2 | 0.15 | center | 30 | F.SilkS | - | 0.7798 | 0.7771 | 0.4 | PASS |
| text-plain | 12 | `H` | 2 | 0.3 | left | 0 | F.SilkS | - | 1.5768 | 1.5674 | 1.1 | PASS |
| text-plain | 13 | `H` | 2 | 0.3 | left | 30 | F.SilkS | - | 1.5770 | 1.5674 | 1.1 | PASS |
| text-plain | 14 | `H` | 2 | 0.3 | center | 0 | F.SilkS | - | 1.5768 | 1.5674 | 0.7 | PASS |
| text-plain | 15 | `H` | 2 | 0.3 | center | 30 | F.SilkS | - | 1.5770 | 1.5674 | 0.7 | PASS |
| text-plain | 16 | `HH` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.7923 | 0.7903 | 0.8 | PASS |
| text-plain | 17 | `HH` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.7924 | 0.7902 | 0.8 | PASS |
| text-plain | 18 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.7923 | 0.7903 | 0.4 | PASS |
| text-plain | 19 | `HH` | 1 | 0.15 | center | 30 | F.SilkS | - | 0.7924 | 0.7902 | 0.4 | PASS |
| text-plain | 20 | `HH` | 1 | 0.3 | left | 0 | F.SilkS | - | 1.3424 | 1.3363 | 1.0 | PASS |
| text-plain | 21 | `HH` | 1 | 0.3 | left | 30 | F.SilkS | - | 1.3426 | 1.3363 | 1.0 | PASS |
| text-plain | 22 | `HH` | 1 | 0.3 | center | 0 | F.SilkS | - | 1.3424 | 1.3363 | 0.6 | PASS |
| text-plain | 23 | `HH` | 1 | 0.3 | center | 30 | F.SilkS | - | 1.3426 | 1.3363 | 0.6 | PASS |
| text-plain | 24 | `HH` | 2 | 0.15 | left | 0 | F.SilkS | - | 1.5595 | 1.5543 | 0.9 | PASS |
| text-plain | 25 | `HH` | 2 | 0.15 | left | 30 | F.SilkS | - | 1.5595 | 1.5543 | 0.9 | PASS |
| text-plain | 26 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | - | 1.5595 | 1.5543 | 0.4 | PASS |
| text-plain | 27 | `HH` | 2 | 0.15 | center | 30 | F.SilkS | - | 1.5595 | 1.5543 | 0.4 | PASS |
| text-plain | 28 | `HH` | 2 | 0.3 | left | 0 | F.SilkS | - | 3.1536 | 3.1348 | 1.1 | PASS |
| text-plain | 29 | `HH` | 2 | 0.3 | left | 30 | F.SilkS | - | 3.1540 | 3.1348 | 1.1 | PASS |
| text-plain | 30 | `HH` | 2 | 0.3 | center | 0 | F.SilkS | - | 3.1536 | 3.1348 | 0.7 | PASS |
| text-plain | 31 | `HH` | 2 | 0.3 | center | 30 | F.SilkS | - | 3.1540 | 3.1348 | 0.7 | PASS |
| text-plain | 32 | `HHHH` | 1 | 0.15 | left | 0 | F.SilkS | - | 1.5847 | 1.5805 | 0.8 | PASS |
| text-plain | 33 | `HHHH` | 1 | 0.15 | left | 30 | F.SilkS | - | 1.5848 | 1.5805 | 0.8 | PASS |
| text-plain | 34 | `HHHH` | 1 | 0.15 | center | 0 | F.SilkS | - | 1.5847 | 1.5805 | 0.4 | PASS |
| text-plain | 35 | `HHHH` | 1 | 0.15 | center | 30 | F.SilkS | - | 1.5848 | 1.5805 | 0.4 | PASS |
| text-plain | 36 | `HHHH` | 1 | 0.3 | left | 0 | F.SilkS | - | 2.6847 | 2.6726 | 1.0 | PASS |
| text-plain | 37 | `HHHH` | 1 | 0.3 | left | 30 | F.SilkS | - | 2.6852 | 2.6726 | 1.0 | PASS |
| text-plain | 38 | `HHHH` | 1 | 0.3 | center | 0 | F.SilkS | - | 2.6847 | 2.6726 | 0.6 | PASS |
| text-plain | 39 | `HHHH` | 1 | 0.3 | center | 30 | F.SilkS | - | 2.6852 | 2.6726 | 0.6 | PASS |
| text-plain | 40 | `HHHH` | 2 | 0.15 | left | 0 | F.SilkS | - | 3.1189 | 3.1087 | 0.9 | PASS |
| text-plain | 41 | `HHHH` | 2 | 0.15 | left | 30 | F.SilkS | - | 3.1190 | 3.1086 | 0.9 | PASS |
| text-plain | 42 | `HHHH` | 2 | 0.15 | center | 0 | F.SilkS | - | 3.1189 | 3.1086 | 0.4 | PASS |
| text-plain | 43 | `HHHH` | 2 | 0.15 | center | 30 | F.SilkS | - | 3.1190 | 3.1086 | 0.4 | PASS |
| text-plain | 44 | `HHHH` | 2 | 0.3 | left | 0 | F.SilkS | - | 6.3072 | 6.2696 | 1.1 | PASS |
| text-plain | 45 | `HHHH` | 2 | 0.3 | left | 30 | F.SilkS | - | 6.3079 | 6.2696 | 1.1 | PASS |
| text-plain | 46 | `HHHH` | 2 | 0.3 | center | 0 | F.SilkS | - | 6.3072 | 6.2696 | 0.7 | PASS |
| text-plain | 47 | `HHHH` | 2 | 0.3 | center | 30 | F.SilkS | - | 6.3079 | 6.2696 | 0.7 | PASS |
| text-plain | 48 | `Hg` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.8035 | 0.8020 | 1.4 | PASS |
| text-plain | 49 | `Hg` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.8034 | 0.8020 | 1.4 | PASS |
| text-plain | 50 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.8035 | 0.8020 | 1.1 | PASS |
| text-plain | 51 | `Hg` | 1 | 0.15 | center | 30 | F.SilkS | - | 0.8034 | 0.8020 | 1.1 | PASS |
| text-plain | 52 | `Hg` | 1 | 0.3 | left | 0 | F.SilkS | - | 1.3475 | 1.3375 | 1.3 | PASS |
| text-plain | 53 | `Hg` | 1 | 0.3 | left | 30 | F.SilkS | - | 1.3476 | 1.3375 | 1.3 | PASS |
| text-plain | 54 | `Hg` | 1 | 0.3 | center | 0 | F.SilkS | - | 1.3475 | 1.3375 | 0.9 | PASS |
| text-plain | 55 | `Hg` | 1 | 0.3 | center | 30 | F.SilkS | - | 1.3476 | 1.3375 | 0.9 | PASS |
| text-plain | 56 | `Hg` | 2 | 0.15 | left | 0 | F.SilkS | - | 1.6022 | 1.5964 | 2.0 | FAIL |
| text-plain | 57 | `Hg` | 2 | 0.15 | left | 30 | F.SilkS | - | 1.6020 | 1.5964 | 2.0 | FAIL |
| text-plain | 58 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | - | 1.6022 | 1.5964 | 1.6 | FAIL |
| text-plain | 59 | `Hg` | 2 | 0.15 | center | 30 | F.SilkS | - | 1.6020 | 1.5964 | 1.6 | FAIL |
| text-plain | 60 | `Hg` | 2 | 0.3 | left | 0 | F.SilkS | - | 3.1996 | 3.1819 | 1.2 | PASS |
| text-plain | 61 | `Hg` | 2 | 0.3 | left | 30 | F.SilkS | - | 3.1997 | 3.1819 | 1.2 | PASS |
| text-plain | 62 | `Hg` | 2 | 0.3 | center | 0 | F.SilkS | - | 3.1996 | 3.1819 | 0.9 | PASS |
| text-plain | 63 | `Hg` | 2 | 0.3 | center | 30 | F.SilkS | - | 3.1997 | 3.1819 | 0.9 | PASS |
| text-plain | 64 | `|` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.2297 | 0.2298 | 0.8 | PASS |
| text-plain | 65 | `|` | 1 | 0.15 | left | 30 | F.SilkS | - | 0.2298 | 0.2298 | 0.8 | PASS |
| text-plain | 66 | `|` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.2297 | 0.2298 | 0.1 | PASS |
| text-plain | 67 | `|` | 1 | 0.15 | center | 30 | F.SilkS | - | 0.2298 | 0.2298 | 0.0 | PASS |
| text-plain | 68 | `|` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.3989 | 0.3991 | 0.9 | PASS |
| text-plain | 69 | `|` | 1 | 0.3 | left | 30 | F.SilkS | - | 0.3990 | 0.3991 | 0.9 | PASS |
| text-plain | 70 | `|` | 1 | 0.3 | center | 0 | F.SilkS | - | 0.3989 | 0.3991 | 0.1 | PASS |
| text-plain | 71 | `|` | 1 | 0.3 | center | 30 | F.SilkS | - | 0.3990 | 0.3991 | 0.0 | PASS |
| text-plain | 72 | `|` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.4419 | 0.4420 | 0.9 | PASS |
| text-plain | 73 | `|` | 2 | 0.15 | left | 30 | F.SilkS | - | 0.4420 | 0.4420 | 0.9 | PASS |
| text-plain | 74 | `|` | 2 | 0.15 | center | 0 | F.SilkS | - | 0.4419 | 0.4420 | 0.0 | PASS |
| text-plain | 75 | `|` | 2 | 0.15 | center | 30 | F.SilkS | - | 0.4420 | 0.4420 | 0.0 | PASS |
| text-plain | 76 | `|` | 2 | 0.3 | left | 0 | F.SilkS | - | 0.9107 | 0.9110 | 0.8 | PASS |
| text-plain | 77 | `|` | 2 | 0.3 | left | 30 | F.SilkS | - | 0.9109 | 0.9110 | 0.8 | PASS |
| text-plain | 78 | `|` | 2 | 0.3 | center | 0 | F.SilkS | - | 0.9107 | 0.9110 | 0.0 | PASS |
| text-plain | 79 | `|` | 2 | 0.3 | center | 30 | F.SilkS | - | 0.9109 | 0.9110 | 0.0 | PASS |
| text-plain | 80 | `H` | 1 | 0.15 | center | 0 | F.SilkS | bold | 0.3962 | 0.3951 | 0.4 | PASS |
| text-plain | 81 | `H` | 2 | 0.15 | center | 0 | F.SilkS | bold | 0.7797 | 0.7771 | 0.4 | PASS |
| text-plain | 82 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | bold | 0.7923 | 0.7903 | 0.4 | PASS |
| text-plain | 83 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | bold | 1.5595 | 1.5543 | 0.4 | PASS |
| text-plain | 84 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | bold | 0.8035 | 0.8020 | 1.1 | PASS |
| text-plain | 85 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | bold | 1.6022 | 1.5964 | 1.6 | FAIL |
| text-plain | 86 | `H` | 1 | 0.15 | center | 0 | F.SilkS | italic | 0.3983 | 0.3973 | 0.4 | PASS |
| text-plain | 87 | `H` | 2 | 0.15 | center | 0 | F.SilkS | italic | 0.7842 | 0.7816 | 0.4 | PASS |
| text-plain | 88 | `HH` | 1 | 0.15 | center | 0 | F.SilkS | italic | 0.7967 | 0.7945 | 0.4 | PASS |
| text-plain | 89 | `HH` | 2 | 0.15 | center | 0 | F.SilkS | italic | 1.5684 | 1.5632 | 0.4 | PASS |
| text-plain | 90 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | italic | 0.8091 | 0.8067 | 1.1 | FAIL |
| text-plain | 91 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | italic | 1.6000 | 1.6066 | 1.1 | PASS |
| text-plain | 92 | `H` | 1 | 0.15 | center | 0 | B.SilkS | back | 0.3962 | 0.3951 | 0.4 | PASS |
| text-plain | 93 | `H` | 2 | 0.15 | center | 0 | B.SilkS | back | 0.7797 | 0.7771 | 0.4 | PASS |
| text-plain | 94 | `HH` | 1 | 0.15 | center | 0 | B.SilkS | back | 0.7923 | 0.7903 | 0.4 | PASS |
| text-plain | 95 | `HH` | 2 | 0.15 | center | 0 | B.SilkS | back | 1.5595 | 1.5544 | 0.4 | PASS |
| text-plain | 96 | `Hg` | 1 | 0.15 | center | 0 | B.SilkS | back | 0.8046 | 0.8021 | 1.1 | FAIL |
| text-plain | 97 | `Hg` | 2 | 0.15 | center | 0 | B.SilkS | back | 1.5987 | 1.5964 | 1.7 | FAIL |
| text-sweep-knockout | 0 | `H` | 0.8 | 0.1 | center | 0 | F.SilkS | - | 0.5753 | 0.5807 | 1.0 | PASS |
| text-sweep-knockout | 1 | `H` | 0.8 | 0.1 | left | 0 | F.SilkS | - | 0.5753 | 0.5807 | 1.4 | PASS |
| text-sweep-knockout | 2 | `Hg` | 0.8 | 0.1 | center | 0 | F.SilkS | - | 1.5259 | 1.5311 | 0.8 | FAIL |
| text-sweep-knockout | 3 | `H` | 0.8 | 0.15 | center | 0 | F.SilkS | - | 0.5635 | 0.5662 | 0.9 | PASS |
| text-sweep-knockout | 4 | `H` | 0.8 | 0.15 | left | 0 | F.SilkS | - | 0.5635 | 0.5662 | 1.2 | PASS |
| text-sweep-knockout | 5 | `Hg` | 0.8 | 0.15 | center | 0 | F.SilkS | - | 1.4583 | 1.4603 | 0.6 | PASS |
| text-sweep-knockout | 6 | `H` | 0.8 | 0.2 | center | 0 | F.SilkS | - | 0.5958 | 0.6011 | 1.0 | PASS |
| text-sweep-knockout | 7 | `H` | 0.8 | 0.2 | left | 0 | F.SilkS | - | 0.5958 | 0.6011 | 1.5 | PASS |
| text-sweep-knockout | 8 | `Hg` | 0.8 | 0.2 | center | 0 | F.SilkS | - | 1.4524 | 1.4625 | 1.0 | FAIL |
| text-sweep-knockout | 9 | `H` | 0.8 | 0.3 | center | 0 | F.SilkS | - | 0.5958 | 0.6011 | 1.0 | PASS |
| text-sweep-knockout | 10 | `H` | 0.8 | 0.3 | left | 0 | F.SilkS | - | 0.5958 | 0.6005 | 1.8 | PASS |
| text-sweep-knockout | 11 | `Hg` | 0.8 | 0.3 | center | 0 | F.SilkS | - | 1.4524 | 1.4616 | 1.0 | FAIL |
| text-sweep-knockout | 12 | `H` | 0.8 | 0.4 | center | 0 | F.SilkS | - | 0.5958 | 0.6002 | 1.0 | PASS |
| text-sweep-knockout | 13 | `H` | 0.8 | 0.4 | left | 0 | F.SilkS | - | 0.5958 | 0.6002 | 2.0 | PASS |
| text-sweep-knockout | 14 | `Hg` | 0.8 | 0.4 | center | 0 | F.SilkS | - | 1.4524 | 1.4616 | 1.0 | FAIL |
| text-sweep-knockout | 15 | `H` | 0.8 | 0.5 | center | 0 | F.SilkS | - | 0.5958 | 0.6005 | 1.1 | PASS |
| text-sweep-knockout | 16 | `H` | 0.8 | 0.5 | left | 0 | F.SilkS | - | 0.5958 | 0.6005 | 2.4 | PASS |
| text-sweep-knockout | 17 | `Hg` | 0.8 | 0.5 | center | 0 | F.SilkS | - | 1.4524 | 1.4622 | 1.0 | FAIL |
| text-sweep-knockout | 18 | `H` | 1 | 0.1 | center | 0 | F.SilkS | - | 0.9121 | 0.9188 | 0.8 | PASS |
| text-sweep-knockout | 19 | `H` | 1 | 0.1 | left | 0 | F.SilkS | - | 0.9121 | 0.9188 | 1.1 | PASS |
| text-sweep-knockout | 20 | `Hg` | 1 | 0.1 | center | 0 | F.SilkS | - | 2.4334 | 2.4405 | 0.7 | FAIL |
| text-sweep-knockout | 21 | `H` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.8960 | 0.8995 | 0.7 | PASS |
| text-sweep-knockout | 22 | `H` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.8960 | 0.8995 | 0.9 | PASS |
| text-sweep-knockout | 23 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | - | 2.3453 | 2.3503 | 0.6 | PASS |
| text-sweep-knockout | 24 | `H` | 1 | 0.2 | center | 0 | F.SilkS | - | 0.8782 | 0.8838 | 0.8 | PASS |
| text-sweep-knockout | 25 | `H` | 1 | 0.2 | left | 0 | F.SilkS | - | 0.8782 | 0.8842 | 1.3 | PASS |
| text-sweep-knockout | 26 | `Hg` | 1 | 0.2 | center | 0 | F.SilkS | - | 2.2590 | 2.2675 | 0.6 | PASS |
| text-sweep-knockout | 27 | `H` | 1 | 0.3 | center | 0 | F.SilkS | - | 0.9308 | 0.9376 | 1.0 | PASS |
| text-sweep-knockout | 28 | `H` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.9308 | 0.9376 | 1.6 | PASS |
| text-sweep-knockout | 29 | `Hg` | 1 | 0.3 | center | 0 | F.SilkS | - | 2.2698 | 2.2845 | 0.8 | PASS |
| text-sweep-knockout | 30 | `H` | 1 | 0.4 | center | 0 | F.SilkS | - | 0.9308 | 0.9376 | 1.0 | PASS |
| text-sweep-knockout | 31 | `H` | 1 | 0.4 | left | 0 | F.SilkS | - | 0.9308 | 0.9376 | 1.8 | PASS |
| text-sweep-knockout | 32 | `Hg` | 1 | 0.4 | center | 0 | F.SilkS | - | 2.2698 | 2.2845 | 0.8 | PASS |
| text-sweep-knockout | 33 | `H` | 1 | 0.5 | center | 0 | F.SilkS | - | 0.9308 | 0.9376 | 1.0 | PASS |
| text-sweep-knockout | 34 | `H` | 1 | 0.5 | left | 0 | F.SilkS | - | 0.9308 | 0.9376 | 2.0 | PASS |
| text-sweep-knockout | 35 | `Hg` | 1 | 0.5 | center | 0 | F.SilkS | - | 2.2698 | 2.2845 | 0.8 | PASS |
| text-sweep-knockout | 36 | `H` | 1.27 | 0.1 | center | 0 | F.SilkS | - | 1.4900 | 1.4983 | 0.6 | PASS |
| text-sweep-knockout | 37 | `H` | 1.27 | 0.1 | left | 0 | F.SilkS | - | 1.4900 | 1.4983 | 0.8 | PASS |
| text-sweep-knockout | 38 | `Hg` | 1.27 | 0.1 | center | 0 | F.SilkS | - | 3.9943 | 4.0028 | 0.6 | FAIL |
| text-sweep-knockout | 39 | `H` | 1.27 | 0.15 | center | 0 | F.SilkS | - | 1.4680 | 1.4724 | 0.5 | PASS |
| text-sweep-knockout | 40 | `H` | 1.27 | 0.15 | left | 0 | F.SilkS | - | 1.4680 | 1.4724 | 0.7 | PASS |
| text-sweep-knockout | 41 | `Hg` | 1.27 | 0.15 | center | 0 | F.SilkS | - | 3.8819 | 3.8869 | 0.5 | FAIL |
| text-sweep-knockout | 42 | `H` | 1.27 | 0.2 | center | 0 | F.SilkS | - | 1.4434 | 1.4507 | 0.6 | PASS |
| text-sweep-knockout | 43 | `H` | 1.27 | 0.2 | left | 0 | F.SilkS | - | 1.4434 | 1.4507 | 1.0 | PASS |
| text-sweep-knockout | 44 | `Hg` | 1.27 | 0.2 | center | 0 | F.SilkS | - | 3.7658 | 3.7793 | 0.5 | FAIL |
| text-sweep-knockout | 45 | `H` | 1.27 | 0.3 | center | 0 | F.SilkS | - | 1.4515 | 1.4619 | 1.0 | PASS |
| text-sweep-knockout | 46 | `H` | 1.27 | 0.3 | left | 0 | F.SilkS | - | 1.4515 | 1.4620 | 1.4 | PASS |
| text-sweep-knockout | 47 | `Hg` | 1.27 | 0.3 | center | 0 | F.SilkS | - | 3.6216 | 3.6382 | 0.7 | PASS |
| text-sweep-knockout | 48 | `H` | 1.27 | 0.4 | center | 0 | F.SilkS | - | 1.4971 | 1.5052 | 1.0 | PASS |
| text-sweep-knockout | 49 | `H` | 1.27 | 0.4 | left | 0 | F.SilkS | - | 1.4971 | 1.5052 | 1.6 | PASS |
| text-sweep-knockout | 50 | `Hg` | 1.27 | 0.4 | center | 0 | F.SilkS | - | 3.6601 | 3.6693 | 0.6 | PASS |
| text-sweep-knockout | 51 | `H` | 1.27 | 0.5 | center | 0 | F.SilkS | - | 1.4971 | 1.5052 | 1.0 | PASS |
| text-sweep-knockout | 52 | `H` | 1.27 | 0.5 | left | 0 | F.SilkS | - | 1.4971 | 1.5052 | 1.7 | PASS |
| text-sweep-knockout | 53 | `Hg` | 1.27 | 0.5 | center | 0 | F.SilkS | - | 3.6601 | 3.6693 | 0.6 | PASS |
| text-sweep-knockout | 54 | `H` | 1.5 | 0.1 | center | 0 | F.SilkS | - | 2.0939 | 2.1032 | 0.5 | PASS |
| text-sweep-knockout | 55 | `H` | 1.5 | 0.1 | left | 0 | F.SilkS | - | 2.0939 | 2.1032 | 0.7 | PASS |
| text-sweep-knockout | 56 | `Hg` | 1.5 | 0.1 | center | 0 | F.SilkS | - | 5.6270 | 5.6374 | 0.5 | FAIL |
| text-sweep-knockout | 57 | `H` | 1.5 | 0.15 | center | 0 | F.SilkS | - | 2.0668 | 2.0720 | 0.4 | PASS |
| text-sweep-knockout | 58 | `H` | 1.5 | 0.15 | left | 0 | F.SilkS | - | 2.0668 | 2.0720 | 0.6 | PASS |
| text-sweep-knockout | 59 | `Hg` | 1.5 | 0.15 | center | 0 | F.SilkS | - | 5.4936 | 5.4995 | 0.4 | FAIL |
| text-sweep-knockout | 60 | `H` | 1.5 | 0.2 | center | 0 | F.SilkS | - | 2.0365 | 2.0467 | 0.5 | PASS |
| text-sweep-knockout | 61 | `H` | 1.5 | 0.2 | left | 0 | F.SilkS | - | 2.0365 | 2.0461 | 0.8 | PASS |
| text-sweep-knockout | 62 | `Hg` | 1.5 | 0.2 | center | 0 | F.SilkS | - | 5.3578 | 5.3707 | 0.4 | PASS |
| text-sweep-knockout | 63 | `H` | 1.5 | 0.3 | center | 0 | F.SilkS | - | 1.9757 | 1.9883 | 0.8 | PASS |
| text-sweep-knockout | 64 | `H` | 1.5 | 0.3 | left | 0 | F.SilkS | - | 1.9757 | 1.9883 | 1.2 | PASS |
| text-sweep-knockout | 65 | `Hg` | 1.5 | 0.3 | center | 0 | F.SilkS | - | 5.0801 | 5.1005 | 0.6 | PASS |
| text-sweep-knockout | 66 | `H` | 1.5 | 0.4 | center | 0 | F.SilkS | - | 2.0785 | 2.0887 | 0.5 | PASS |
| text-sweep-knockout | 67 | `H` | 1.5 | 0.4 | left | 0 | F.SilkS | - | 2.0785 | 2.0887 | 1.3 | PASS |
| text-sweep-knockout | 68 | `Hg` | 1.5 | 0.4 | center | 0 | F.SilkS | - | 5.0939 | 5.1016 | 0.3 | PASS |
| text-sweep-knockout | 69 | `H` | 1.5 | 0.5 | center | 0 | F.SilkS | - | 2.0785 | 2.0887 | 0.5 | PASS |
| text-sweep-knockout | 70 | `H` | 1.5 | 0.5 | left | 0 | F.SilkS | - | 2.0785 | 2.0887 | 1.4 | PASS |
| text-sweep-knockout | 71 | `Hg` | 1.5 | 0.5 | center | 0 | F.SilkS | - | 5.0939 | 5.1016 | 0.3 | PASS |
| text-sweep-knockout | 72 | `H` | 2 | 0.1 | center | 0 | F.SilkS | - | 3.7606 | 3.7728 | 0.3 | PASS |
| text-sweep-knockout | 73 | `H` | 2 | 0.1 | left | 0 | F.SilkS | - | 3.7606 | 3.7728 | 0.5 | PASS |
| text-sweep-knockout | 74 | `Hg` | 2 | 0.1 | center | 0 | F.SilkS | - | 10.1381 | 10.1559 | 0.5 | FAIL |
| text-sweep-knockout | 75 | `H` | 2 | 0.15 | center | 0 | F.SilkS | - | 3.7226 | 3.7296 | 0.3 | PASS |
| text-sweep-knockout | 76 | `H` | 2 | 0.15 | left | 0 | F.SilkS | - | 3.7226 | 3.7296 | 0.5 | PASS |
| text-sweep-knockout | 77 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | - | 9.9627 | 9.9696 | 0.4 | FAIL |
| text-sweep-knockout | 78 | `H` | 2 | 0.2 | center | 0 | F.SilkS | - | 3.6798 | 3.6936 | 0.4 | PASS |
| text-sweep-knockout | 79 | `H` | 2 | 0.2 | left | 0 | F.SilkS | - | 3.6798 | 3.6936 | 0.6 | PASS |
| text-sweep-knockout | 80 | `Hg` | 2 | 0.2 | center | 0 | F.SilkS | - | 9.7784 | 9.7956 | 0.3 | PASS |
| text-sweep-knockout | 81 | `H` | 2 | 0.3 | center | 0 | F.SilkS | - | 3.5919 | 3.6092 | 0.6 | PASS |
| text-sweep-knockout | 82 | `H` | 2 | 0.3 | left | 0 | F.SilkS | - | 3.5919 | 3.6092 | 0.9 | PASS |
| text-sweep-knockout | 83 | `Hg` | 2 | 0.3 | center | 0 | F.SilkS | - | 9.3986 | 9.4261 | 0.4 | PASS |
| text-sweep-knockout | 84 | `H` | 2 | 0.4 | center | 0 | F.SilkS | - | 3.4898 | 3.5033 | 0.4 | PASS |
| text-sweep-knockout | 85 | `H` | 2 | 0.4 | left | 0 | F.SilkS | - | 3.4898 | 3.5033 | 1.0 | PASS |
| text-sweep-knockout | 86 | `Hg` | 2 | 0.4 | center | 0 | F.SilkS | - | 8.9987 | 9.0054 | 0.2 | PASS |
| text-sweep-knockout | 87 | `H` | 2 | 0.5 | center | 0 | F.SilkS | - | 3.6949 | 3.7151 | 0.6 | PASS |
| text-sweep-knockout | 88 | `H` | 2 | 0.5 | left | 0 | F.SilkS | - | 3.6949 | 3.7151 | 1.3 | FAIL |
| text-sweep-knockout | 89 | `Hg` | 2 | 0.5 | center | 0 | F.SilkS | - | 9.0518 | 9.0660 | 0.3 | PASS |
| text-sweep-knockout | 90 | `H` | 3 | 0.1 | center | 0 | F.SilkS | - | 8.5491 | 8.5671 | 0.2 | PASS |
| text-sweep-knockout | 91 | `H` | 3 | 0.1 | left | 0 | F.SilkS | - | 8.5491 | 8.5671 | 0.4 | PASS |
| text-sweep-knockout | 92 | `Hg` | 3 | 0.1 | center | 0 | F.SilkS | - | 23.1213 | 23.1558 | 0.4 | FAIL |
| text-sweep-knockout | 93 | `H` | 3 | 0.15 | center | 0 | F.SilkS | - | 8.4892 | 8.4998 | 0.2 | PASS |
| text-sweep-knockout | 94 | `H` | 3 | 0.15 | left | 0 | F.SilkS | - | 8.4892 | 8.4998 | 0.3 | PASS |
| text-sweep-knockout | 95 | `Hg` | 3 | 0.15 | center | 0 | F.SilkS | - | 22.8687 | 22.8724 | 0.3 | FAIL |
| text-sweep-knockout | 96 | `H` | 3 | 0.2 | center | 0 | F.SilkS | - | 8.4215 | 8.4425 | 0.3 | PASS |
| text-sweep-knockout | 97 | `H` | 3 | 0.2 | left | 0 | F.SilkS | - | 8.4215 | 8.4425 | 0.4 | PASS |
| text-sweep-knockout | 98 | `Hg` | 3 | 0.2 | center | 0 | F.SilkS | - | 22.5852 | 22.6053 | 0.2 | FAIL |
| text-sweep-knockout | 99 | `H` | 3 | 0.3 | center | 0 | F.SilkS | - | 8.2794 | 8.3062 | 0.4 | PASS |
| text-sweep-knockout | 100 | `H` | 3 | 0.3 | left | 0 | F.SilkS | - | 8.2794 | 8.3062 | 0.6 | PASS |
| text-sweep-knockout | 101 | `Hg` | 3 | 0.3 | center | 0 | F.SilkS | - | 21.9986 | 22.0384 | 0.3 | FAIL |
| text-sweep-knockout | 102 | `H` | 3 | 0.4 | center | 0 | F.SilkS | - | 8.1116 | 8.1305 | 0.2 | PASS |
| text-sweep-knockout | 103 | `H` | 3 | 0.4 | left | 0 | F.SilkS | - | 8.1116 | 8.1305 | 0.6 | PASS |
| text-sweep-knockout | 104 | `Hg` | 3 | 0.4 | center | 0 | F.SilkS | - | 21.3780 | 21.3800 | 0.2 | FAIL |
| text-sweep-knockout | 105 | `H` | 3 | 0.5 | center | 0 | F.SilkS | - | 7.9775 | 8.0048 | 0.4 | PASS |
| text-sweep-knockout | 106 | `H` | 3 | 0.5 | left | 0 | F.SilkS | - | 7.9775 | 8.0048 | 0.9 | FAIL |
| text-sweep-knockout | 107 | `Hg` | 3 | 0.5 | center | 0 | F.SilkS | - | 20.8039 | 20.8169 | 0.2 | FAIL |
| text-sweep-plain | 0 | `H` | 0.8 | 0.1 | center | 0 | F.SilkS | - | 0.2112 | 0.2113 | 0.1 | PASS |
| text-sweep-plain | 1 | `H` | 0.8 | 0.1 | left | 0 | F.SilkS | - | 0.2112 | 0.2113 | 0.7 | PASS |
| text-sweep-plain | 2 | `Hg` | 0.8 | 0.1 | center | 0 | F.SilkS | - | 0.4305 | 0.4301 | 1.6 | FAIL |
| text-sweep-plain | 3 | `H` | 0.8 | 0.15 | center | 0 | F.SilkS | - | 0.3195 | 0.3188 | 0.4 | PASS |
| text-sweep-plain | 4 | `H` | 0.8 | 0.15 | left | 0 | F.SilkS | - | 0.3195 | 0.3188 | 0.8 | PASS |
| text-sweep-plain | 5 | `Hg` | 0.8 | 0.15 | center | 0 | F.SilkS | - | 0.6435 | 0.6433 | 0.9 | PASS |
| text-sweep-plain | 6 | `H` | 0.8 | 0.2 | center | 0 | F.SilkS | - | 0.4295 | 0.4275 | 0.6 | PASS |
| text-sweep-plain | 7 | `H` | 0.8 | 0.2 | left | 0 | F.SilkS | - | 0.4295 | 0.4275 | 1.0 | PASS |
| text-sweep-plain | 8 | `Hg` | 0.8 | 0.2 | center | 0 | F.SilkS | - | 0.8615 | 0.8558 | 1.0 | PASS |
| text-sweep-plain | 9 | `H` | 0.8 | 0.3 | center | 0 | F.SilkS | - | 0.4295 | 0.4275 | 0.6 | PASS |
| text-sweep-plain | 10 | `H` | 0.8 | 0.3 | left | 0 | F.SilkS | - | 0.4295 | 0.4275 | 1.2 | PASS |
| text-sweep-plain | 11 | `Hg` | 0.8 | 0.3 | center | 0 | F.SilkS | - | 0.8615 | 0.8557 | 1.0 | PASS |
| text-sweep-plain | 12 | `H` | 0.8 | 0.4 | center | 0 | F.SilkS | - | 0.4295 | 0.4275 | 0.6 | PASS |
| text-sweep-plain | 13 | `H` | 0.8 | 0.4 | left | 0 | F.SilkS | - | 0.4295 | 0.4275 | 1.4 | PASS |
| text-sweep-plain | 14 | `Hg` | 0.8 | 0.4 | center | 0 | F.SilkS | - | 0.8615 | 0.8557 | 1.0 | PASS |
| text-sweep-plain | 15 | `H` | 0.8 | 0.5 | center | 0 | F.SilkS | - | 0.4295 | 0.4275 | 0.6 | PASS |
| text-sweep-plain | 16 | `H` | 0.8 | 0.5 | left | 0 | F.SilkS | - | 0.4295 | 0.4275 | 1.6 | PASS |
| text-sweep-plain | 17 | `Hg` | 0.8 | 0.5 | center | 0 | F.SilkS | - | 0.8615 | 0.8558 | 1.0 | PASS |
| text-sweep-plain | 18 | `H` | 1 | 0.1 | center | 0 | F.SilkS | - | 0.2627 | 0.2628 | 0.1 | PASS |
| text-sweep-plain | 19 | `H` | 1 | 0.1 | left | 0 | F.SilkS | - | 0.2627 | 0.2628 | 0.7 | PASS |
| text-sweep-plain | 20 | `Hg` | 1 | 0.1 | center | 0 | F.SilkS | - | 0.5382 | 0.5369 | 2.0 | FAIL |
| text-sweep-plain | 21 | `H` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.3962 | 0.3951 | 0.4 | PASS |
| text-sweep-plain | 22 | `H` | 1 | 0.15 | left | 0 | F.SilkS | - | 0.3962 | 0.3951 | 0.8 | PASS |
| text-sweep-plain | 23 | `Hg` | 1 | 0.15 | center | 0 | F.SilkS | - | 0.8035 | 0.8020 | 1.1 | PASS |
| text-sweep-plain | 24 | `H` | 1 | 0.2 | center | 0 | F.SilkS | - | 0.5312 | 0.5284 | 0.6 | PASS |
| text-sweep-plain | 25 | `H` | 1 | 0.2 | left | 0 | F.SilkS | - | 0.5312 | 0.5284 | 1.0 | PASS |
| text-sweep-plain | 26 | `Hg` | 1 | 0.2 | center | 0 | F.SilkS | - | 1.0694 | 1.0649 | 0.8 | PASS |
| text-sweep-plain | 27 | `H` | 1 | 0.3 | center | 0 | F.SilkS | - | 0.6712 | 0.6681 | 0.6 | PASS |
| text-sweep-plain | 28 | `H` | 1 | 0.3 | left | 0 | F.SilkS | - | 0.6712 | 0.6681 | 1.0 | PASS |
| text-sweep-plain | 29 | `Hg` | 1 | 0.3 | center | 0 | F.SilkS | - | 1.3475 | 1.3375 | 0.9 | PASS |
| text-sweep-plain | 30 | `H` | 1 | 0.4 | center | 0 | F.SilkS | - | 0.6712 | 0.6681 | 0.6 | PASS |
| text-sweep-plain | 31 | `H` | 1 | 0.4 | left | 0 | F.SilkS | - | 0.6712 | 0.6681 | 1.2 | PASS |
| text-sweep-plain | 32 | `Hg` | 1 | 0.4 | center | 0 | F.SilkS | - | 1.3475 | 1.3375 | 0.9 | PASS |
| text-sweep-plain | 33 | `H` | 1 | 0.5 | center | 0 | F.SilkS | - | 0.6712 | 0.6681 | 0.6 | PASS |
| text-sweep-plain | 34 | `H` | 1 | 0.5 | left | 0 | F.SilkS | - | 0.6712 | 0.6681 | 1.4 | PASS |
| text-sweep-plain | 35 | `Hg` | 1 | 0.5 | center | 0 | F.SilkS | - | 1.3475 | 1.3375 | 0.9 | PASS |
| text-sweep-plain | 36 | `H` | 1.27 | 0.1 | center | 0 | F.SilkS | - | 0.3321 | 0.3322 | 0.1 | PASS |
| text-sweep-plain | 37 | `H` | 1.27 | 0.1 | left | 0 | F.SilkS | - | 0.3321 | 0.3322 | 0.7 | PASS |
| text-sweep-plain | 38 | `Hg` | 1.27 | 0.1 | center | 0 | F.SilkS | - | 0.6848 | 0.6817 | 2.5 | FAIL |
| text-sweep-plain | 39 | `H` | 1.27 | 0.15 | center | 0 | F.SilkS | - | 0.4997 | 0.4983 | 0.4 | PASS |
| text-sweep-plain | 40 | `H` | 1.27 | 0.15 | left | 0 | F.SilkS | - | 0.4997 | 0.4983 | 0.8 | PASS |
| text-sweep-plain | 41 | `Hg` | 1.27 | 0.15 | center | 0 | F.SilkS | - | 1.0189 | 1.0164 | 1.2 | PASS |
| text-sweep-plain | 42 | `H` | 1.27 | 0.2 | center | 0 | F.SilkS | - | 0.6685 | 0.6646 | 0.7 | PASS |
| text-sweep-plain | 43 | `H` | 1.27 | 0.2 | left | 0 | F.SilkS | - | 0.6685 | 0.6646 | 1.1 | PASS |
| text-sweep-plain | 44 | `Hg` | 1.27 | 0.2 | center | 0 | F.SilkS | - | 1.3539 | 1.3475 | 0.9 | PASS |
| text-sweep-plain | 45 | `H` | 1.27 | 0.3 | center | 0 | F.SilkS | - | 1.0200 | 1.0151 | 0.6 | PASS |
| text-sweep-plain | 46 | `H` | 1.27 | 0.3 | left | 0 | F.SilkS | - | 1.0200 | 1.0151 | 1.0 | PASS |
| text-sweep-plain | 47 | `Hg` | 1.27 | 0.3 | center | 0 | F.SilkS | - | 2.0456 | 2.0357 | 0.7 | PASS |
| text-sweep-plain | 48 | `H` | 1.27 | 0.4 | center | 0 | F.SilkS | - | 1.0870 | 1.0860 | 0.3 | PASS |
| text-sweep-plain | 49 | `H` | 1.27 | 0.4 | left | 0 | F.SilkS | - | 1.0870 | 1.0860 | 0.9 | PASS |
| text-sweep-plain | 50 | `Hg` | 1.27 | 0.4 | center | 0 | F.SilkS | - | 2.1758 | 2.1734 | 0.5 | PASS |
| text-sweep-plain | 51 | `H` | 1.27 | 0.5 | center | 0 | F.SilkS | - | 1.0870 | 1.0860 | 0.3 | PASS |
| text-sweep-plain | 52 | `H` | 1.27 | 0.5 | left | 0 | F.SilkS | - | 1.0870 | 1.0860 | 1.0 | PASS |
| text-sweep-plain | 53 | `Hg` | 1.27 | 0.5 | center | 0 | F.SilkS | - | 2.1758 | 2.1734 | 0.5 | PASS |
| text-sweep-plain | 54 | `H` | 1.5 | 0.1 | center | 0 | F.SilkS | - | 0.3912 | 0.3913 | 0.1 | PASS |
| text-sweep-plain | 55 | `H` | 1.5 | 0.1 | left | 0 | F.SilkS | - | 0.3912 | 0.3913 | 0.8 | PASS |
| text-sweep-plain | 56 | `Hg` | 1.5 | 0.1 | center | 0 | F.SilkS | - | 0.8095 | 0.8048 | 2.9 | FAIL |
| text-sweep-plain | 57 | `H` | 1.5 | 0.15 | center | 0 | F.SilkS | - | 0.5880 | 0.5862 | 0.4 | PASS |
| text-sweep-plain | 58 | `H` | 1.5 | 0.15 | left | 0 | F.SilkS | - | 0.5880 | 0.5862 | 0.9 | PASS |
| text-sweep-plain | 59 | `Hg` | 1.5 | 0.15 | center | 0 | F.SilkS | - | 1.2021 | 1.1991 | 1.4 | FAIL |
| text-sweep-plain | 60 | `H` | 1.5 | 0.2 | center | 0 | F.SilkS | - | 0.7854 | 0.7806 | 0.7 | PASS |
| text-sweep-plain | 61 | `H` | 1.5 | 0.2 | left | 0 | F.SilkS | - | 0.7854 | 0.7806 | 1.1 | PASS |
| text-sweep-plain | 62 | `Hg` | 1.5 | 0.2 | center | 0 | F.SilkS | - | 1.5967 | 1.5887 | 0.9 | PASS |
| text-sweep-plain | 63 | `H` | 1.5 | 0.3 | center | 0 | F.SilkS | - | 1.1954 | 1.1891 | 0.6 | PASS |
| text-sweep-plain | 64 | `H` | 1.5 | 0.3 | left | 0 | F.SilkS | - | 1.1954 | 1.1891 | 1.0 | PASS |
| text-sweep-plain | 65 | `Hg` | 1.5 | 0.3 | center | 0 | F.SilkS | - | 2.4090 | 2.3965 | 0.8 | PASS |
| text-sweep-plain | 66 | `H` | 1.5 | 0.4 | center | 0 | F.SilkS | - | 1.5259 | 1.5261 | 0.0 | PASS |
| text-sweep-plain | 67 | `H` | 1.5 | 0.4 | left | 0 | F.SilkS | - | 1.5259 | 1.5261 | 0.6 | PASS |
| text-sweep-plain | 68 | `Hg` | 1.5 | 0.4 | center | 0 | F.SilkS | - | 3.0474 | 3.0490 | 0.1 | PASS |
| text-sweep-plain | 69 | `H` | 1.5 | 0.5 | center | 0 | F.SilkS | - | 1.5259 | 1.5261 | 0.0 | PASS |
| text-sweep-plain | 70 | `H` | 1.5 | 0.5 | left | 0 | F.SilkS | - | 1.5259 | 1.5261 | 0.8 | PASS |
| text-sweep-plain | 71 | `Hg` | 1.5 | 0.5 | center | 0 | F.SilkS | - | 3.0474 | 3.0490 | 0.1 | PASS |
| text-sweep-plain | 72 | `H` | 2 | 0.1 | center | 0 | F.SilkS | - | 0.5198 | 0.5199 | 0.0 | PASS |
| text-sweep-plain | 73 | `H` | 2 | 0.1 | left | 0 | F.SilkS | - | 0.5198 | 0.5199 | 0.8 | PASS |
| text-sweep-plain | 74 | `Hg` | 2 | 0.1 | center | 0 | F.SilkS | - | 1.0826 | 1.0723 | 3.8 | FAIL |
| text-sweep-plain | 75 | `H` | 2 | 0.15 | center | 0 | F.SilkS | - | 0.7797 | 0.7772 | 0.4 | PASS |
| text-sweep-plain | 76 | `H` | 2 | 0.15 | left | 0 | F.SilkS | - | 0.7797 | 0.7772 | 0.9 | PASS |
| text-sweep-plain | 77 | `Hg` | 2 | 0.15 | center | 0 | F.SilkS | - | 1.6022 | 1.5964 | 1.6 | FAIL |
| text-sweep-plain | 78 | `H` | 2 | 0.2 | center | 0 | F.SilkS | - | 1.0397 | 1.0328 | 0.7 | PASS |
| text-sweep-plain | 79 | `H` | 2 | 0.2 | left | 0 | F.SilkS | - | 1.0397 | 1.0328 | 1.1 | PASS |
| text-sweep-plain | 80 | `Hg` | 2 | 0.2 | center | 0 | F.SilkS | - | 2.1227 | 2.1130 | 1.0 | PASS |
| text-sweep-plain | 81 | `H` | 2 | 0.3 | center | 0 | F.SilkS | - | 1.5768 | 1.5674 | 0.7 | PASS |
| text-sweep-plain | 82 | `H` | 2 | 0.3 | left | 0 | F.SilkS | - | 1.5768 | 1.5674 | 1.1 | PASS |
| text-sweep-plain | 83 | `Hg` | 2 | 0.3 | center | 0 | F.SilkS | - | 3.1996 | 3.1819 | 0.9 | PASS |
| text-sweep-plain | 84 | `H` | 2 | 0.4 | center | 0 | F.SilkS | - | 2.1477 | 2.1478 | 0.0 | PASS |
| text-sweep-plain | 85 | `H` | 2 | 0.4 | left | 0 | F.SilkS | - | 2.1477 | 2.1478 | 0.6 | PASS |
| text-sweep-plain | 86 | `Hg` | 2 | 0.4 | center | 0 | F.SilkS | - | 4.3178 | 4.3241 | 0.2 | PASS |
| text-sweep-plain | 87 | `H` | 2 | 0.5 | center | 0 | F.SilkS | - | 2.7131 | 2.7135 | 0.0 | PASS |
| text-sweep-plain | 88 | `H` | 2 | 0.5 | left | 0 | F.SilkS | - | 2.7131 | 2.7135 | 0.6 | PASS |
| text-sweep-plain | 89 | `Hg` | 2 | 0.5 | center | 0 | F.SilkS | - | 5.4216 | 5.4260 | 0.1 | PASS |
| text-sweep-plain | 90 | `H` | 3 | 0.1 | center | 0 | F.SilkS | - | 0.7769 | 0.7771 | 0.0 | PASS |
| text-sweep-plain | 91 | `H` | 3 | 0.1 | left | 0 | F.SilkS | - | 0.7769 | 0.7771 | 1.0 | PASS |
| text-sweep-plain | 92 | `Hg` | 3 | 0.1 | center | 0 | F.SilkS | - | 1.6343 | 1.6074 | 5.6 | FAIL |
| text-sweep-plain | 93 | `H` | 3 | 0.15 | center | 0 | F.SilkS | - | 1.1633 | 1.1592 | 0.4 | PASS |
| text-sweep-plain | 94 | `H` | 3 | 0.15 | left | 0 | F.SilkS | - | 1.1633 | 1.1592 | 1.0 | PASS |
| text-sweep-plain | 95 | `Hg` | 3 | 0.15 | center | 0 | F.SilkS | - | 2.3916 | 2.3914 | 2.0 | FAIL |
| text-sweep-plain | 96 | `H` | 3 | 0.2 | center | 0 | F.SilkS | - | 1.5482 | 1.5372 | 0.7 | PASS |
| text-sweep-plain | 97 | `H` | 3 | 0.2 | left | 0 | F.SilkS | - | 1.5482 | 1.5372 | 1.2 | PASS |
| text-sweep-plain | 98 | `Hg` | 3 | 0.2 | center | 0 | F.SilkS | - | 3.1729 | 3.1623 | 1.3 | FAIL |
| text-sweep-plain | 99 | `H` | 3 | 0.3 | center | 0 | F.SilkS | - | 2.3396 | 2.3240 | 0.7 | PASS |
| text-sweep-plain | 100 | `H` | 3 | 0.3 | left | 0 | F.SilkS | - | 2.3396 | 2.3240 | 1.1 | PASS |
| text-sweep-plain | 101 | `Hg` | 3 | 0.3 | center | 0 | F.SilkS | - | 4.7790 | 4.7546 | 1.0 | FAIL |
| text-sweep-plain | 102 | `H` | 3 | 0.4 | center | 0 | F.SilkS | - | 3.1763 | 3.1764 | 0.0 | PASS |
| text-sweep-plain | 103 | `H` | 3 | 0.4 | left | 0 | F.SilkS | - | 3.1763 | 3.1764 | 0.6 | PASS |
| text-sweep-plain | 104 | `Hg` | 3 | 0.4 | center | 0 | F.SilkS | - | 6.4436 | 6.4601 | 0.3 | FAIL |
| text-sweep-plain | 105 | `H` | 3 | 0.5 | center | 0 | F.SilkS | - | 3.9988 | 3.9992 | 0.0 | PASS |
| text-sweep-plain | 106 | `H` | 3 | 0.5 | left | 0 | F.SilkS | - | 3.9988 | 3.9992 | 0.6 | PASS |
| text-sweep-plain | 107 | `Hg` | 3 | 0.5 | center | 0 | F.SilkS | - | 8.0781 | 8.0918 | 0.2 | FAIL |
