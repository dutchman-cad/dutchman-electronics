# KiCad STEP layer comparison, November 30, 2026

Measured with the owner-supplied `layers.py` on gd90-1, using KiCad only as a
command-line tool. Inputs are the existing CC0 test boards and the owner's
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
were polygon approximation, not missing copper. Existing contour-based
custom pad primitives still have the older contour approximation.

Text centers on its advance width. Centering the visible ink instead moved
`R1` by 0.030238 mm at 1.27 mm height: its measured left edge is
123.987618, while main emitted 123.957381. Symmetric H-only samples did not
expose this error. Left/right justification retains its measured rules.

Residual failures are retained in the comparison, not waived:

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
