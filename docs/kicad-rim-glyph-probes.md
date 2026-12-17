# KiCad glyph circle probes

We made six original CC0 boards to separate stroke-end circles from curves
that KiCad retains across several strokes of a glyph. We used KiCad 10 STEP
exports as measurements; we consulted no KiCad source or web material.
The export includes tracks, pads, zones, silkscreen, and solder mask.

Each board contains one centered default-font R, g, or 1 at (125, 115),
3 by 3 mm, on F.SilkS. Each pair changes only the pen width, from 0.1 to
0.2 mm. The rectangle is 50 by 30 mm, thickness 1.6 mm. We generate them
with `fixtures/kicad/rim_glyph_probe.py`; their READMEs record the inputs.
The reader test checks the dimensions within 0.001 mm and verifies that
only the width changes between partners.

## Measured circles

Coordinates below use X right and Y up, in millimeters. The complete centers,
radii, and endpoints are in [the measurement record](measurements/kicad-rim-glyphs.json).
Counts describe the reference silkscreen face, including its holes.

| Glyph | Pen width mm | Reference circles | Selected retained radii mm |
|---|---:|---:|---|
| R | 0.1 | 6 | 0.050000, 0.863503184, 0.758003878, 0.758007701 |
| R | 0.2 | 5 | 0.100000, 0.701593970, 0.701602016 |
| g | 0.1 | 7 | 1.342453392, 0.765075516, 0.863698030, 0.758002615, 0.757997957 |
| g | 0.2 | 5 | 0.701600400, 0.701596969, 0.701588122 |
| 1 | 0.1 | 3 | 0.050000 |
| 1 | 0.2 | 4 | 0.100000, 0.098547745 |

For R at width 0.1, the outer bowl circle has center
(125.142815802, -114.168329431), radius 0.863503184. Its two inner
quarter circles have centers (125.146981263, -114.164247109) and
(125.146978147, -114.172491775). A straight vertical edge separates
them at x = 125.878571. The outer bowl of the width-0.2 partner remains
lines in the STEP export. We must preserve that distinction.

For g at width 0.1, the large circle has center
(125.435069691, -115.383204483), radius 1.342453392. This confirms that
the broad curve identified in [our earlier ink measurements](kicad-ink-findings.md)
is not just a missing small stroke cap.

## Rejected reconstruction

We tried uniting coarse text capsules, removing vertices within 0.003 mm,
and finding circular runs with a three-point seed and 0.001 mm radial
agreement, followed by a first/middle/last circle. One resistor label then
passed both outline and circle-count checks, but the width pairs rejected
the general rule. It could bend the straight between the inner R quarters,
add an outer R circle where the reference has lines, and worsen the g outline.
Reversing contour traversal and using a different simplifier did not establish
parity. Equal circle counts did not imply equal centers, radii, or boundaries.

We removed these fitting experiments from the exporter. We retain the probes
and measurements so a future correction can be checked against the negative
cases as well. No export behavior changes in this investigation. The silk,
copper, and mask residuals remain unresolved; these measurements do not change
any comparison threshold or establish STEP parity.
