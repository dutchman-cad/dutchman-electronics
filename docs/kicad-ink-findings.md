# KiCad ink and custom-pad boundary measurements

We use the existing original CC0 fixtures and KiCad 10 STEP
and Gerber exports as tools. No KiCad source or web material was used.
Distances below are in millimeters, in the neutral model's board coordinates.
They describe exported geometry, not an inferred file layout or an assertion
about KiCad's implementation.

## Largest text-sweep difference

On the plain text sweep, the largest reference-to-package boundary distance
is 0.071642047 at (175.664071953, -385.374745034), with the nearest package
point at (175.735714, -385.374745034). This is the left edge of the lowercase
g in centered Hg, height 3, pen 0.1, centered at (175, -385).
KiCad's Gerber centerline has a straight vertical segment at x = 175.785714,
from y = -385.811228 to -384.954085. The package's left edge is the expected
0.05 mm from that centerline. The STEP boundary instead follows a broad
circle: its sampled x decreases to 175.664072 and then increases again.
Changing a glyph's advance or its whole placement would move the correct
segments as well. The observed mismatch requires matching the STEP curve
construction, rather than adjusting the underlying font grid.

## Custom-pad copper

The pad-arcs top copper worst package point is (118.928394, -108.980094).
Its nearest reference boundary point is (118.175062561, -108.177877497),
1.100481520 mm away. This lies on U1's ring primitive. The STEP export's
outer ring geometry is fragmented on top, while the bottom ring remains a
closed region with a hole. For example, the unturned top fragment has bounds
(116.654162, -108.979225) to (118.415374, -106.802183) and area 0.719937 mm2;
the corresponding bottom ring has area 2.226305 mm2 and one hole. The ring
anchor is a separate region in both cases. The package retains the complete
ring from the file. This discrepancy remains unresolved; deleting arbitrary
parts of a ring is not supported by the board's documented primitive numbers.

## Mask precision

Before this mask change, pad-arcs top mask's worst reference point was
(117.331441384, -107.183773748), 0.010136596 mm from the package boundary.
Custom-pad openings were constructed with the general contour helper's
0.02 mm chord budget. They now use the selected KiCad geometry budget,
0.0005 mm, including the contour and any positive growth strokes. A regression
test checks the documented 1.35 mm ring radius, with zero and positive growth.
The final comparison table determines whether the complete opening passes.

Our layer comparison now records both endpoints and direction of each
worst distance in `hausdorff_worst`, with the existing certified refinement.
Its text output also prints these diagnostics for failing outline rows.
The acceptance thresholds are unchanged.

## Validation limit

Our comparison verifies the via-tenting correction. It also
includes a copper-text stroke experiment that was subsequently reverted
because it increased Hausdorff distance. Its 247 PASS / 55 FAIL totals over
302 rows are not final retained-code results. All 70 silk rim-count failures
remain in that run, despite the package now carrying arc annotations.

We have not completed the final comparison for this change.
The new custom-pad mask precision path passes its regression test,
but its full layer comparison is unverified.
All five requested Rust checks pass on the retained work. The full requested
STEP parity goal is unfinished.

## The STEP writer's outline simplification

The broad g circle above, and the 0.017 mm bulge over the "2" on the stk
boards, come from KiCad's STEP writer simplifying the united silkscreen
outline: chords within 0.003 mm, then circles through short runs of the
surviving vertices. We describe the rules we measured, how closely they
reproduce KiCad's exports, and the cases they still miss (including this g) in
[the STEP outline measurements](kicad-step-outline.md).
