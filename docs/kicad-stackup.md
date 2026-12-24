# KiCad 10.0.8 STEP: thickness rule for every case (observed)

We observed these measurements only from kicad-cli 10.0.8 STEP exports of our own CC0 test boards. No KiCad source. All numbers mm. Each board has R1 top, R2 bottom (model box.step, z 0.02..0.47), a track and a filled zone on every copper layer.

## The rule (covers all 15 boards below)

**Which numbers KiCad uses.** If the file has a `(stackup ...)`, KiCad uses ONLY the stack-up and ignores the general `(thickness)` completely (cases 4a and 4b: sum 1.6 with general 2.0, and sum 1.2 with general 1.6, both follow the sum). If there is no stack-up, it behaves as if the file had its default stack-up: outer copper 0.035, mask 0.01, inner copper 0.035, and one dielectric that takes up the rest of the general thickness T.

**Checked again with KiCad 10.0.9**, on boards KiCad itself saved (`k10-stack-over` and `k10-stack-under`): with a general thickness of 1.6 and a stack-up of 2.0 or 1.2, KiCad keeps both numbers in the file, and the STEP and GLB bodies are 1.91 and 1.11 high, as the stack-up says.

**Definitions.** cuF, cuB = outer copper thicknesses (F.Cu, B.Cu). Dielectrics and inner coppers are stacked from the BOTTOM up. Mask and silkscreen/paste layers in the stack-up are not part of the body.

1. **Board body:** z from 0 to D, where
   - with stack-up: D = (sum of all dielectric layers) + (sum of all INNER copper layers) = everything between B.Cu's top face and F.Cu's bottom face;
   - without stack-up and with both mask layers: D = T - 0.09 (= T - 2*(0.035 + 0.01)), for 2, 4, and 6 layers alike (T = 0.4 gives 0.31, 1.6 gives 1.51, 3.2 gives 3.11; a 4-layer board without stack-up at T 1.6 also gives 1.51).
   The STEP has one body solid; it has no separate dielectric solids.
2. **Bottom copper** (tracks, zones, pads): z from -cuB to 0. **Top copper:** D to D + cuF. Tracks and zones give identical bands.
3. **Pads:** same bands plus EXTRA = 0.005 on the outward face only: top D .. D + cuF + 0.005, bottom -(cuB + 0.005) .. 0 (zero EXTRA with `--no-extra-pad-thickness`, which changes nothing else).
4. **Inner copper** layer k (k = 1.. from the top), thickness ci_k:
   - with stack-up: stack the layers from z = 0 upward in stack-up order from B.Cu: z = (bottom face of the layer) = sum of the dielectric and inner copper thicknesses below it; the layer occupies [z, z + ci_k]. (Check: the top dielectric ends exactly at D.)
   - without stack-up: all inner coppers are 0.035 thick and the copper layers (bottom faces of B.Cu, In_n .., F.Cu) are evenly spaced: with n copper layers numbered from the bottom i = 0..n-1, the bottom face of layer i is z_i = -0.035 + i * (D + 0.035) / (n - 1) (4-layer, D 1.51: -0.035, 0.48, 0.995, 1.51).
5. **Mask faces** (`--include-soldermask`, flat faces; only the copper thickness matters, not the mask thickness): top at D + cuF + 0.015, bottom at -(cuB + 0.015).
6. **Part model plane** (model z = 0 before the model's own offset): top parts at z = D + cuF + 0.05, bottom parts at z = -(cuB + 0.05), and a bottom part's model is mirrored (model point z lands at -(cuB + 0.05 + offset z + z_model)). The 0.05 is a constant, independent of the mask and of the extra pad flag.
7. Mask and silkscreen heights seen earlier (flat faces): silkscreen faces at D + cuF + 0.04 (top) and -(cuB + 0.04) (bottom), see [our layer comparison](kicad-layer-comparison.md).

Before the correction, module 0.1.3 used: body 0 .. general T, top plane = T, bottom plane 0, copper top at T.

## Plated through-hole lining (our choice)

We line plated through holes from z = 0 to z = D, across the board body only.
This is our geometry choice, not a measured KiCad barrel range; the measurements
above do not establish the lining's endpoints.

## Raw table (z ranges, mm)

| board | stack-up / general | body | R1 top: model origin z | R2 bottom: model origin z | bottom copper (track/zone) | top copper (track/zone) | inner copper bands bottom to top | pads top | pads bottom | pads top, no extra | mask face bottom / top |
|---|---|---|---|---|---|---|---|---|---|---|---|
| stk-4layer-nostack | none, general 1.6, | 0..1.51 | 1.5950 | -0.0850 | -0.035..0 | 1.51..1.545 | 0.48..0.515; 0.995..1.03 | 1.51..1.55 | -0.04..0 | 1.51..1.545 | -0.05 / 1.56 |
| stk-4layer | stack-up, general 1.5425, sum of layers 1.5425 | 0..1.4525 | 1.5375 | -0.0850 | -0.035..0 | 1.4525..1.4875 | 0.25..0.2675; 1.2675..1.3025 | 1.4525..1.4925 | -0.04..0 | 1.4525..1.4875 | -0.05 / 1.5025 |
| stk-6layer | stack-up, general 1.365, sum of layers 1.365 | 0..1.275 | 1.3600 | -0.0850 | -0.035..0 | 1.275..1.31 | 0.12..0.1375; 0.6375..0.6725; 0.8225..0.8575; 1.1575..1.175 | 1.275..1.315 | -0.04..0 | 1.275..1.31 | -0.05 / 1.325 |
| stk-asym-cu | stack-up, general 1.625, sum of layers 1.625 | 0..1.5 | 1.6200 | -0.0850 | -0.035..0 | 1.5..1.57 | - | 1.5..1.575 | -0.04..0 | 1.5..1.57 | -0.05 / 1.585 |
| stk-mismatch-sum1.2-gen1.6 | stack-up, general 1.6, sum of layers 1.2 | 0..1.11 | 1.1950 | -0.0850 | -0.035..0 | 1.11..1.145 | - | 1.11..1.15 | -0.04..0 | 1.11..1.145 | -0.05 / 1.16 |
| stk-mismatch-sum1.6-gen2.0 | stack-up, general 2, sum of layers 1.6 | 0..1.51 | 1.5950 | -0.0850 | -0.035..0 | 1.51..1.545 | - | 1.51..1.55 | -0.04..0 | 1.51..1.545 | -0.05 / 1.56 |
| stk-nostack-T0.4 | none, general 0.4, | 0..0.31 | 0.3950 | -0.0850 | -0.035..0 | 0.31..0.345 | - | 0.31..0.35 | -0.04..0 | 0.31..0.345 | -0.05 / 0.36 |
| stk-nostack-T0.6 | none, general 0.6, | 0..0.51 | 0.5950 | -0.0850 | -0.035..0 | 0.51..0.545 | - | 0.51..0.55 | -0.04..0 | 0.51..0.545 | -0.05 / 0.56 |
| stk-nostack-T0.8 | none, general 0.8, | 0..0.71 | 0.7950 | -0.0850 | -0.035..0 | 0.71..0.745 | - | 0.71..0.75 | -0.04..0 | 0.71..0.745 | -0.05 / 0.76 |
| stk-nostack-T1.0 | none, general 1, | 0..0.91 | 0.9950 | -0.0850 | -0.035..0 | 0.91..0.945 | - | 0.91..0.95 | -0.04..0 | 0.91..0.945 | -0.05 / 0.96 |
| stk-nostack-T1.2 | none, general 1.2, | 0..1.11 | 1.1950 | -0.0850 | -0.035..0 | 1.11..1.145 | - | 1.11..1.15 | -0.04..0 | 1.11..1.145 | -0.05 / 1.16 |
| stk-nostack-T1.6 | none, general 1.6, | 0..1.51 | 1.5950 | -0.0850 | -0.035..0 | 1.51..1.545 | - | 1.51..1.55 | -0.04..0 | 1.51..1.545 | -0.05 / 1.56 |
| stk-nostack-T2.0 | none, general 2, | 0..1.91 | 1.9950 | -0.0850 | -0.035..0 | 1.91..1.945 | - | 1.91..1.95 | -0.04..0 | 1.91..1.945 | -0.05 / 1.96 |
| stk-nostack-T2.4 | none, general 2.4, | 0..2.31 | 2.3950 | -0.0850 | -0.035..0 | 2.31..2.345 | - | 2.31..2.35 | -0.04..0 | 2.31..2.345 | -0.05 / 2.36 |
| stk-nostack-T3.2 | none, general 3.2, | 0..3.11 | 3.1950 | -0.0850 | -0.035..0 | 3.11..3.145 | - | 3.11..3.15 | -0.04..0 | 3.11..3.145 | -0.05 / 3.16 |

stack-ups used (top to bottom, thickness): 4layer = F.Cu 0.035, prepreg 0.15, In1 0.035, core 1.0, In2 0.0175, prepreg 0.25, B.Cu 0.035; 6layer = F.Cu 0.035, pp 0.1, In1 0.0175, core 0.3, In2 0.035, pp 0.15, In3 0.035, core 0.5, In4 0.0175, pp 0.12, B.Cu 0.035; asym-cu = F.Cu 0.07, dielectric 1.5, B.Cu 0.035; all with 0.01 masks (see each board's `stack.json` for the exact list).

Case map: 1 = stk-nostack-T*; 2 = stk-asym-cu; 3 = stk-4layer, stk-6layer; 4a = stk-mismatch-sum1.6-gen2.0, 4b = stk-mismatch-sum1.2-gen1.6; 5 = stk-4layer-nostack.

# Earlier measurements (first experiment)

We observed these measurements only from kicad-cli 10.0.8 STEP output of our own CC0 test boards. No KiCad source read. Model z in the table is the model's own z (generated test box: min z 0.02, model offset z 0.1 on one-resistor/one-bottom-resistor; stock R_0603 min z 0.0 on user-like). All numbers mm.

## Formulas (symmetric stack-ups only were tested: same copper thickness on both sides)

Let D = sum of the dielectric layers' thicknesses in the stack-up (core + prepreg), cu = outer copper thickness (F.Cu = B.Cu), EXTRA = 0.005 unless `--no-extra-pad-thickness`.

- **Board body**: z from 0 to D. Not the general `(thickness)` (case b: general 1.6, body 1.4) and not affected by mask or copper (case c: no mask layers, same body). With no `(stackup)` in the file D = T - 0.09 (T = general thickness; 1.51 only because T was 1.6; see the rule at the top).
- **Top copper** sits on z = D .. D + cu; **bottom copper** on z = -cu .. 0.
- **Pads** (`--include-pads`): top z = D .. D + cu + EXTRA; bottom z = -(cu + EXTRA) .. 0. (EXTRA is 0.005 by default, 0 with `--no-extra-pad-thickness`: 1.55 becomes 1.545, -0.04 becomes -0.035.)
- **Component model plane** (the z of the model's own z = 0, before the model's offset): top parts at **z_top = D + cu + 0.05**; bottom parts mirrored at **z_bot = -(cu + 0.05)**, i.e. a bottom model point with model z m and offset z o lands at z = -(cu + 0.05 + o + m). The 0.05 is constant: it does not change with the mask thickness (0.01 or 0.02), with no mask layers, or with the extra-pad flag. Top parts: model point z = z_top + o + m.
- **Mask faces** (`--include-soldermask`, flat faces): bottom face at z = -(cu + 0.015) (a: -0.05, b: -0.085), same in case c with no mask layer and independent of the mask thickness. Top face not read separately (taken as D + cu + 0.015 by symmetry; not measured).
- The `--no-extra-pad-thickness` flag changes only the pad solids, not the body, not the model plane, not the mask.

Before the stack-up correction (0.1.3), the module used body 0 .. 1.6 (general thickness), top plane 1.6, bottom plane 0.0. The measured target is: body 0..D, top plane D + cu + 0.05, bottom plane -(cu + 0.05).

## Numbers (measured)

| board | stack-up | flag | body z min..max | pad z (lowest..highest) | mask face z (bottom) | top part: R1 z min | bottom part: R z max |
|---|---|---|---|---|---|---|---|
| one-resistor | none in file | default | 0 .. 1.51 | 1.51 .. 1.55 | -0.05 | 1.715 (= 1.595 + offset 0.1 + model 0.02) | - |
| one-resistor | none in file | no-extra | 0 .. 1.51 | 1.51 .. 1.545 | -0.05 | 1.715 | - |
| one-bottom-resistor | none in file | default | 0 .. 1.51 | -0.04 .. 0 | -0.05 | - | -0.105 (= -(0.085 + model 0.02)) |
| one-bottom-resistor | none in file | no-extra | 0 .. 1.51 | -0.035 .. 0 | -0.05 | - | -0.105 |
| user-like | none (python-made) | default | 0 .. 1.51 | -0.04 .. 1.55 | -0.05 | 1.595 | -0.085 |
| user-like | none | no-extra | 0 .. 1.51 | -0.035 .. 1.545 | -0.05 | 1.595 | -0.085 |
| user-like | (a) | default / no-extra | 0 .. 1.51 | -0.04 .. 1.55 / -0.035 .. 1.545 | -0.05 | 1.595 | -0.085 |
| one-bottom-resistor | (a) cu 0.035, D 1.51, mask 0.01 | default | 0 .. 1.51 | -0.04 .. 0 | -0.05 | - | -0.105 |
| one-bottom-resistor | (a) | no-extra | 0 .. 1.51 | -0.035 .. 0 | -0.05 | - | -0.105 |
| one-bottom-resistor | (b) cu 0.07, D 1.4, mask 0.02, general 1.6 | default | 0 .. 1.4 | -0.075 .. 0 | -0.085 | - | -0.14 |
| one-bottom-resistor | (b) | no-extra | 0 .. 1.4 | -0.07 .. 0 | -0.085 | - | -0.14 |
| one-bottom-resistor | (c) cu 0.035, D 1.51, no mask layers | default | 0 .. 1.51 | -0.04 .. 0 | -0.05 | - | -0.105 |
| one-bottom-resistor | (c) | no-extra | 0 .. 1.51 | -0.035 .. 0 | -0.05 | - | -0.105 |
| one-resistor | (b) | default | 0 .. 1.4 | 1.4 .. 1.475 | -0.085 | 1.64 (= 1.4 + 0.07 + 0.05 + 0.12) | - |
| one-resistor | (b) | no-extra | 0 .. 1.4 | 1.4 .. 1.47 | -0.085 | 1.64 | - |
| one-resistor | (c) | default / no-extra | 0 .. 1.51 | 1.51 .. 1.55 / 1.545 | -0.05 | 1.715 | - |
| one-resistor | (d) extra check: cu 0.035, D 1.0, mask 0.01 | default / no-extra | 0 .. 1.0 | 1.0 .. 1.04 / 1.035 | -0.05 | 1.205 (= 1.0 + 0.035 + 0.05 + 0.12) | - |

Not tested: asymmetric copper (top vs bottom), inner copper layers and several dielectrics (assumed D = sum of dielectrics, outer copper only counts per side), non-default pad EXTRA values.

## Package geometry

We deliberately retain the measured 0.05 mm component gap above outer copper on both sides. It is independent of mask thickness. We draw mask as a solid coat with the recorded thickness (default 0.01 mm); KiCad's flat STEP mask faces instead use a fixed 0.015 mm above copper. We place the flat coat above outer copper on both sides. The conformal coat keeps its relief over bare laminate and drapes the copper edges up to the same outer envelope. Silkscreen follows that coat. We retain the laminate sheet at the body face.

We line through holes across the body (0..D). The measurement table does not give barrel bounds, so we do not claim a measured extension through the outer copper. Blind and buried linings retain their layer spans clipped to the body.

## Default stack without mask layers

We also exported the CC0 `silk-arc-along`, `silk-arc-chords`, `silk-arc-turns`,
and `silk-rule-radius-10` boards, whose layer tables contain neither mask side.
At general thickness 1.6 mm their core top is 1.53 mm and their ink plane is
1.605 mm. The absent mask layers contribute no thickness: we subtract the two
0.035 mm copper layers, with 0.01 mm for each mask side present in the file.
A listed mask layer in an otherwise incomplete stack remains present when we
fall back to the default dielectric calculation.
The same radius-10 board with only F.Mask added exports a 1.52 mm core, and
with both mask layers 1.51 mm, so each mask side present takes 0.01 mm.
Without a layer table at all it also exports 1.51 mm: KiCad then uses its
default layers, which include both masks.
